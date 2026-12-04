package com.comptus.fueros

import uniffi.rhtn_ffi.Delivery
import uniffi.rhtn_ffi.Participant
import uniffi.rhtn_ffi.ThreadEntry
import uniffi.rhtn_ffi.ThreadPerson
import uniffi.rhtn_ffi.ThreadRecord
import uniffi.rhtn_ffi.ThreadSettled

/**
 * **An identity's conversations at rest, as this shell asks the kernel
 * for them** (`light-client-requirements.md` §9, APP-015; `rhtn_ffi::threads`)
 * [author, 2026-11-14].
 *
 * The store is the kernel's since 2026-11-29 [author: "Now"]: the files,
 * their sealing, the framing of a record and the walk of a page were
 * written here once and in the desktop once, and are written once now,
 * behind the boundary, in each identity's own storage. What is left here
 * is the shapes [Front] holds a conversation in, and the six calls put
 * into them.
 */
class Threads(private val p: Participant) {

    /** A thread as the index lists it: enough for the list screen, nothing of what was said. */
    data class Entry(val peer: String, val name: String, val direct: Boolean)

    /** One record of a thread: a message, or a delivery change to one. */
    sealed class Record {
        data class Said(
            val mine: Boolean,
            val who: String,
            val text: String,
            val delivery: Front.Delivery,
            val reason: String?,
            val atSec: Long = 0L,
        ) : Record()
        data class Settled(val id: Long, val delivery: Front.Delivery, val reason: String?) : Record()
    }

    /**
     * A page read backwards: the messages in file order, where the page
     * before it ends (null: the file's start was reached), delivery changes
     * met whose message lies earlier still, and whether a record refused to
     * open — the walk stops there and what opened is returned.
     */
    data class Page(
        val messages: List<Front.Message>,
        val before: Long?,
        val pending: Map<Long, Record.Settled>,
        val broken: Boolean,
    )

    /** The threads the index names; none where there is no index or it does not open. */
    fun index(): List<Entry> = p.threadIndex().map { Entry(it.peer, it.name, it.direct) }

    fun writeIndex(entries: List<Entry>): Boolean =
        p.threadWriteIndex(entries.map { ThreadEntry(it.peer, it.name, it.direct) })

    /**
     * **What this identity chose about the people it talks to, and each
     * thread's unread count** [author, 2026-11-23]. None where there is
     * none or it does not open.
     */
    fun people(): Map<String, Front.Person> = p.threadPeople().mapValues { (_, c) ->
        Front.Person(c.colour, c.muted, c.silent, c.blocked, c.unread.toInt())
    }

    fun writePeople(people: Map<String, Front.Person>): Boolean = p.threadWritePeople(
        people.mapValues { (_, c) ->
            ThreadPerson(c.colour, c.muted, c.silent, c.blocked, c.unread.coerceAtLeast(0).toUInt())
        },
    )

    /** Append one record to the thread with `peer`; the record's id, or null where the storage did not take it. */
    fun append(peer: String, record: Record): Long? = p.threadAppend(
        peer,
        when (record) {
            is Record.Said -> ThreadRecord.Said(record.mine, record.who, record.text, kernel(record.delivery), record.reason, record.atSec)
            is Record.Settled -> ThreadRecord.Settled(ThreadSettled(record.id, kernel(record.delivery), record.reason))
        },
    )

    /**
     * The newest `n` messages before `before` (the thread's end where null),
     * delivery changes folded in — `pending` carries the ones an earlier
     * page met for messages that lie here.
     */
    fun page(peer: String, before: Long?, n: Int, pending: Map<Long, Record.Settled> = emptyMap()): Page {
        val page = p.threadPage(
            peer,
            before,
            n.coerceAtLeast(0).toUInt(),
            pending.values.map { ThreadSettled(it.id, kernel(it.delivery), it.reason) },
        )
        return Page(
            page.messages.map { Front.Message(it.id, it.mine, it.who, it.text, shell(it.delivery), it.reason, it.at) },
            page.before,
            page.pending.associate { it.id to Record.Settled(it.id, shell(it.delivery), it.reason) },
            page.broken,
        )
    }

    companion object {
        /** How many messages a page holds. */
        const val PAGE = 50

        private fun kernel(d: Front.Delivery): Delivery = when (d) {
            Front.Delivery.SENDING -> Delivery.SENDING
            Front.Delivery.SENT -> Delivery.SENT
            Front.Delivery.UNSENT -> Delivery.UNSENT
        }

        private fun shell(d: Delivery): Front.Delivery = when (d) {
            Delivery.SENDING -> Front.Delivery.SENDING
            Delivery.SENT -> Front.Delivery.SENT
            Delivery.UNSENT -> Front.Delivery.UNSENT
        }
    }
}
