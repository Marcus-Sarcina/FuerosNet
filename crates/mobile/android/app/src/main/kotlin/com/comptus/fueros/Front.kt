package com.comptus.fueros

/**
 * The kernel's front: the UI state a screen renders, kept apart from the
 * kernel so it depends on nothing a JVM test cannot hold — no Android, no
 * binding, no participant.
 *
 * A screen binds, is rendered once against the state so far, and rendered
 * again on every change; a screen that has gone is a null sink; a stale
 * unbind from a replaced screen does not silence its replacement. State and
 * the bound screen move together under one lock, so a screen never renders
 * a half-applied change and a bind never races a mutation.
 */
class Front {

    /**
     * What a bound screen is told: re-read the accessors and redraw. Called
     * on the kernel's thread, under the lock, so a screen posts to its own
     * thread and never reads back synchronously into the kernel.
     */
    interface Ui {
        /** Re-read the accessors and redraw. */
        fun render()
    }

    /**
     * How far an outgoing message got. **Never delivered or read**: the
     * protocol carries no receipt, so the furthest honest state is that the
     * kernel accepted the message for carriage — a submission, not a
     * delivery (`light-client-requirements.md` §9; the screens sheet's C2).
     */
    enum class Delivery {
        /** Handed to the kernel, which has not yet said. */
        SENDING,
        /** The kernel accepted it for carriage. */
        SENT,
        /** The kernel refused it, and [Message.reason] says why. */
        UNSENT,
    }

    /** One message on a thread, as a screen shows it. */
    data class Message(
        /** This shell's own ordinal, which gives the thread its order. */
        val id: Long,
        /** Whether this side sent it. */
        val mine: Boolean,
        /** Who sent it, as a screen names them. */
        val who: String,
        /** The text. */
        val text: String,
        /** How far it got, for one this side sent. */
        val delivery: Delivery,
        /** Why it was refused, where it was. */
        val reason: String?,
        /** Unix seconds when the message was sent or received (0 for legacy messages without a timestamp). */
        val atSec: Long = 0L,
    )

    /** One conversation, as a screen shows it. */
    data class Thread(
        /**
         * **Whose conversation this is** — step 2b of the browser model
         * [author, 2026-11-11]: each {identity, subnet} is sandboxed from
         * every other on the device, so a thread is keyed by the identity
         * that holds it and the peer, never by the peer alone — two
         * identities' conversations with one party are two threads, and a
         * reply goes out as the one that holds it ([Gateway.send]).
         */
        val by: String,
        /** The counterparty's keyhash in hex, which with [by] identifies the thread. */
        val peerKey: String,
        /** What to call them on screen. */
        val peerName: String,
        /** Whether the last message went over the direct path. */
        val direct: Boolean,
        /** The messages, oldest first. */
        val messages: List<Message>,
        /** Earlier messages exist on disk that this snapshot does not hold ([earlier] reads them). */
        val more: Boolean = false,
        /** **Its sender is unattributed** [author, 2026-11-19]: named by the
         *  alias it carried, and not answered — a reply goes only to a
         *  contact [author, 2026-11-20]. */
        val unverified: Boolean = false,
        /** **What arrived on it since it was last on screen** [author,
         *  2026-11-23]: its card's count, and the direct-message orb's
         *  unless it is muted. */
        val unread: Int = 0,
        /** Whether the newest page of messages has been read from storage. */
        val loaded: Boolean = true,
        /** Unix seconds of the most recent message activity observed on this thread. */
        val lastAtSec: Long = 0L,
    )

    /**
     * **What this person has chosen about one party** [author, 2026-11-23],
     * per identity as a thread is, and the thread's unread count with it:
     * kept beside the threads, sealed as they are ([Threads.people]).
     */
    data class Person(
        /** **The colour they are shown in**, by the palette's name; none
         *  for the one their key gives them ([Chrome.personColour]). */
        val colour: String? = null,
        /** **Muted**: arrivals are kept and counted on the thread's card,
         *  and neither raise the orb's count nor the shade. */
        val muted: Boolean = false,
        /** **Notifications muted**: arrivals count as any do, and are not
         *  told in the shade. */
        val silent: Boolean = false,
        /** **Blocked**: arrivals are dropped as they come, never kept or
         *  shown. */
        val blocked: Boolean = false,
        /** What arrived since the thread was last on screen. */
        val unread: Int = 0,
    )

    private class Convo(val by: String, val peer: String, var name: String) {
        var direct: Boolean = false
        /** The last arrival could not be attributed; one that could clears it. */
        var unverified: Boolean = false
        /** The messages read or written in this process: the newest page and what came after it. */
        val messages = mutableListOf<Message>()
        /** Whether a page has been read; a thread is read when its conversation is opened, not at start. */
        var loaded = false
        /** Where the next earlier page ends; null once the thread's start has been read. */
        var before: Long? = null
        /** Delivery changes met for messages that lie in a page not read yet. */
        val pending = HashMap<Long, Threads.Record.Settled>()
        /** Unix seconds of the most recent activity on this thread. */
        var lastAtSec: Long = 0L
    }

    private val lock = Any()
    private var ui: Ui? = null
    private var statusLine = "starting the kernel…"
    private var provisioned = false
    private val notices = mutableListOf<String>()
    // insertion order is thread order: the peer provisioned first sits first
    private val convos = linkedMapOf<String, Convo>()
    private val people = HashMap<String, Person>()
    /** The thread on screen, by its key, where one is. */
    private var showing: String? = null
    private var seq = 0L

    // ---- binding, the S05 lifecycle ------------------------------------

    /** Bind a screen and render it once against the state so far. */
    fun bind(u: Ui) {
        synchronized(lock) {
            ui = u
            u.render()
        }
    }

    /** Unbind, if this is still the screen bound: a late unbind from a
     *  screen already replaced must not silence its replacement. */
    fun unbind(u: Ui) {
        synchronized(lock) {
            if (ui === u) {
                ui = null
            }
        }
    }

    /**
     * **The store, as the shell wires it** (`light-client-requirements.md`
     * §9, APP-015) [author, 2026-11-14]: a record appended as it
     * accumulates, the index written when a thread is added or renamed,
     * a page read when a conversation is opened. Absent, conversations
     * live in this process alone.
     */
    var appender: ((by: String, peer: String, record: Threads.Record) -> Long?)? = null
    var indexer: ((by: String) -> Unit)? = null
    var loader: ((by: String, peer: String, before: Long?, pending: Map<Long, Threads.Record.Settled>) -> Threads.Page?)? = null
    /** Write what `by` has chosen about the people it talks to, and their counts ([people]). */
    var peopler: ((by: String) -> Unit)? = null

    private fun changed() {
        // under the lock, so what a render reads is the state this change
        // produced and not the next one
        ui?.render()
    }

    /** An identity's threads as its index names them: listed here, read when opened. */
    fun restore(by: String, entries: List<Threads.Entry>) {
        synchronized(lock) {
            for (e in entries) {
                val c = convos.getOrPut(key(by, e.peer)) { Convo(by, e.peer, e.name) }
                c.name = e.name
                c.direct = e.direct
            }
            changed()
        }
    }

    /** What an identity chose about the people it talks to, as its store held it. */
    fun restorePeople(by: String, held: Map<String, Person>) {
        synchronized(lock) {
            for ((peer, p) in held) people[key(by, peer)] = p
            changed()
        }
    }

    /** What `by` has chosen about each party, by their keyhash: what its store keeps. */
    fun people(by: String): Map<String, Person> =
        synchronized(lock) {
            people.filterKeys { it.startsWith("$by/") }
                .mapKeys { it.key.removePrefix("$by/") }
                .filterValues { it != Person() }
        }

    /** What `by` has chosen about `peerKey`. */
    fun person(by: String, peerKey: String): Person =
        synchronized(lock) { people[key(by, peerKey)] ?: Person() }

    /** **Change what is chosen about a party**, and keep it. */
    fun choose(by: String, peerKey: String, change: (Person) -> Person) {
        synchronized(lock) {
            val k = key(by, peerKey)
            people[k] = change(people[k] ?: Person())
            peopler?.invoke(by)
            changed()
        }
    }

    /** **A thread is on screen**: what arrived on it is seen, and what
     *  arrives while it shows is seen as it comes. */
    fun showing(by: String, peerKey: String) {
        synchronized(lock) {
            val k = key(by, peerKey)
            showing = k
            val p = people[k]
            if (p != null && p.unread > 0) {
                people[k] = p.copy(unread = 0)
                peopler?.invoke(by)
            }
            changed()
        }
    }

    /** That thread is on screen no more. */
    fun hidden(by: String, peerKey: String) {
        synchronized(lock) { if (showing == key(by, peerKey)) showing = null }
    }

    /** **The direct-message orb's count**: what arrived unseen on every
     *  thread that is not muted. */
    fun unseen(): Int =
        synchronized(lock) { people.values.filter { !it.muted && !it.blocked }.sumOf { it.unread } }

    /** What the index of `by` should say now. */
    fun entries(by: String): List<Threads.Entry> =
        synchronized(lock) { convos.values.filter { it.by == by }.map { Threads.Entry(it.peer, it.name, it.direct) } }

    /** **Open a conversation**: its newest page read, once, from the store. */
    fun open(by: String, peerKey: String) {
        val load = loader ?: return
        val (peer, pending) = synchronized(lock) {
            val c = convos[key(by, peerKey)] ?: return
            if (c.loaded) return
            Pair(c.peer, HashMap(c.pending))
        }
        val page = load(by, peer, null, pending) ?: return
        synchronized(lock) {
            val c = convos[key(by, peerKey)] ?: return
            if (c.loaded) return
            c.loaded = true
            c.messages.addAll(0, page.messages)
            if (c.lastAtSec == 0L) {
                c.lastAtSec = page.messages.lastOrNull { it.atSec > 0L }?.atSec ?: 0L
            }
            c.before = page.before
            c.pending.clear()
            c.pending.putAll(page.pending)
            changed()
        }
    }

    /** **Read the page before the earliest one held**, when the person asks for it. */
    fun earlier(by: String, peerKey: String) {
        val load = loader ?: return
        val (peer, before, pending) = synchronized(lock) {
            val c = convos[key(by, peerKey)] ?: return
            val b = c.before ?: return
            Triple(c.peer, b, HashMap(c.pending))
        }
        val page = load(by, peer, before, pending) ?: return
        synchronized(lock) {
            val c = convos[key(by, peerKey)] ?: return
            if (c.before != before) return
            c.messages.addAll(0, page.messages)
            c.before = page.before
            c.pending.clear()
            c.pending.putAll(page.pending)
            changed()
        }
    }

    /** A record written for a conversation; the id the store gave it, or the process's own where there is no store. */
    private fun written(c: Convo, record: Threads.Record): Long {
        val id = appender?.invoke(c.by, c.peer, record) ?: seq++
        if (!c.loaded) {
            // what was written in this process is the newest, and what the
            // file held before it is the page before
            c.loaded = true
            c.before = if (appender != null && id > 0) id else null
        }
        return id
    }

    // ---- accessors: snapshots under the lock ---------------------------

    fun status(): String = synchronized(lock) { statusLine }

    /** Whether the kernel has a session and material published. */
    fun provisioned(): Boolean = synchronized(lock) { provisioned }

    /** The notice lines, oldest first, at most [NOTICE_LINES] of them. */
    fun notices(): List<String> = synchronized(lock) { notices.toList() }

    /** Every conversation this shell holds. */
    fun threads(): List<Thread> =
        synchronized(lock) { convos.values.map { it.snapshot() } }

    /** The conversation with `peerKey`, where there is one. */
    fun thread(by: String, peerKey: String): Thread? =
        synchronized(lock) { convos[key(by, peerKey)]?.snapshot() }

    /** The one key a conversation has: the identity that holds it and the peer. */
    private fun key(by: String, peerKey: String) = "$by/$peerKey"

    private fun Convo.snapshot() =
        Thread(
            by, peer, name, direct, messages.toList(), more = before != null, unverified = unverified,
            unread = people[key(by, peer)]?.unread ?: 0,
            loaded = loaded,
            lastAtSec = lastAtSec,
        )

    // ---- mutators: the kernel's side -----------------------------------

    fun setStatus(line: String) {
        synchronized(lock) {
            statusLine = line
            changed()
        }
    }

    /** Say whether the kernel is provisioned, and redraw. */
    fun setProvisioned(yes: Boolean) {
        synchronized(lock) {
            provisioned = yes
            changed()
        }
    }

    /** A system line — provisioning guidance, a refusal not tied to one
     *  message. Bounded: an unbounded log is a leak the process never
     *  recovers from. */
    fun note(line: String) {
        synchronized(lock) {
            notices.add(line)
            while (notices.size > NOTICE_LINES) {
                notices.removeAt(0)
            }
            changed()
        }
    }

    /** The peer this device was provisioned to talk to is known: its thread
     *  exists from here, empty until something is said. */
    fun peerKnown(by: String, peerKey: String, name: String) {
        synchronized(lock) {
            val k = key(by, peerKey)
            val had = convos[k]
            val c = convos.getOrPut(k) { Convo(by, peerKey, name) }
            val renamed = had == null || c.name != name
            c.name = name
            if (renamed) indexer?.invoke(by)
            changed()
        }
    }

    /** Whether a direct path to the peer is held now: **status, never a
     *  choice** — the path order is fixed (design §12.6.3). */
    fun directPath(by: String, peerKey: String, held: Boolean) {
        synchronized(lock) {
            convos[key(by, peerKey)]?.let {
                if (it.direct != held) {
                    it.direct = held
                    indexer?.invoke(by)
                }
                changed()
            }
        }
    }

    /** An arrival, attributed to its sender: the name it came with is the
     *  attribution and the thread's name from here. [unverified] where the
     *  kernel could not attribute it: the thread is then not answered.
     *
     *  **Whether to tell it in the shade**: not for a party blocked, whose
     *  arrival is dropped here unkept, nor muted or with notifications
     *  muted, nor for the thread on screen, where it is seen as it comes. */
    fun incoming(by: String, peerKey: String, name: String, text: String, unverified: Boolean = false): Boolean {
        synchronized(lock) {
            val k = key(by, peerKey)
            val p = people[k] ?: Person()
            if (p.blocked) return false
            val had = convos[k]
            val c = convos.getOrPut(k) { Convo(by, peerKey, name) }
            val listed = had == null || c.name != name
            c.name = name
            c.unverified = unverified
            val nowSec = System.currentTimeMillis() / 1000
            val id = written(c, Threads.Record.Said(false, name, text, Delivery.SENT, null, nowSec))
            c.messages.add(Message(id, false, name, text, Delivery.SENT, null, nowSec))
            c.lastAtSec = nowSec
            if (listed) indexer?.invoke(by)
            val seen = showing == k
            if (!seen) {
                people[k] = p.copy(unread = p.unread + 1)
                peopler?.invoke(by)
            }
            changed()
            return !seen && !p.muted && !p.silent
        }
    }

    /** An outgoing message, in flight. Returns its id for [settle]. */
    fun outgoing(by: String, peerKey: String, text: String): Long {
        synchronized(lock) {
            val k = key(by, peerKey)
            val had = convos[k]
            val c = convos.getOrPut(k) { Convo(by, peerKey, peerKey) }
            val nowSec = System.currentTimeMillis() / 1000
            val id = written(c, Threads.Record.Said(true, "me", text, Delivery.SENDING, null, nowSec))
            c.messages.add(Message(id, true, "me", text, Delivery.SENDING, null, nowSec))
            c.lastAtSec = nowSec
            if (had == null) indexer?.invoke(by)
            changed()
            return id
        }
    }

    /** The kernel's send returned: sent for carriage, or unsent with why. */
    fun settle(by: String, peerKey: String, id: Long, delivery: Delivery, reason: String?) {
        synchronized(lock) {
            val c = convos[key(by, peerKey)] ?: return
            appender?.invoke(by, c.peer, Threads.Record.Settled(id, delivery, reason))
            val i = c.messages.indexOfFirst { it.id == id }
            if (i >= 0) {
                c.messages[i] = c.messages[i].copy(delivery = delivery, reason = reason)
                changed()
            }
        }
    }

    private companion object {
        /** How many notice lines are kept; the oldest goes first. */
        const val NOTICE_LINES = 200
    }
}
