package com.comptus.fueros

import android.content.Context
import uniffi.rhtn_shell.hostOf

/**
 * **What an operator's instances are owed, done without the operator**
 * [author, 2026-10-27: an instance wanting its run renewed is never a
 * notice, "the client delivers a fresh batch the moment it hears, with no
 * screen involved"] (`light-client-requirements.md` §10;
 * `infra-client-requirements.md` §4.4, §7).
 *
 * Three things an instance cannot do for itself, each signed or stated
 * by the device that holds the seed: its run renewed before it lapses,
 * its horizon told to it, and its records re-signed where its address
 * moved. They ran when the Operator screen drew its list, so an operator
 * who never opened that screen let all three lapse. **They run when this
 * identity attaches**, which is the one thing an operator's phone does
 * whether or not anybody is looking at it, and the screen asks for the
 * same visit rather than keeping a copy of it.
 *
 * **Where it works it says nothing**; what could not be done is one line,
 * to the screen that asked or to the notes where nothing asked.
 *
 * **Invitations are not here.** One goes through the person's own
 * messaging app, which is theirs to send from, so it stays with the
 * screen they are looking at.
 */
object Upkeep {

    /**
     * **How long before a run ends the next is signed**, in seconds:
     * thirty days of a run's ninety [author, 2026-11-28]
     * (`light-client-requirements.md` §10).
     */
    const val RENEW_WITHIN_SECONDS = 30L * 24 * 3600

    /** The credentials a run carries (`infra-client-requirements.md` §7). */
    const val RUN = 45

    /**
     * **How long after a visit the next attach makes another**: an attach
     * follows every change of network, and a visit opens a session to the
     * machine, so one a half-day is what an attach asks for. The screen's
     * own visit is not held to it.
     */
    const val REVISIT_MILLIS = 12L * 3600 * 1000

    /** Whether a run ending at `runEnds` is owed its next, at `now`, in seconds. */
    fun owesRenewal(runEnds: Long, now: Long): Boolean =
        runEnds > 0 && runEnds - now < RENEW_WITHIN_SECONDS

    /** Whether an assigned instance's signed anchor entry disagrees with the
     *  subtree the node counts beneath itself (`infra-client-requirements.md`
     *  §4.4) [bench, 2026-11-30]. */
    fun owesAnchorResign(unassigned: Boolean, claims: Long?, seqno: Int?, subtree: Long): Boolean =
        !unassigned && claims != null && seqno != null && claims != subtree

    /** Whether an attach at `now` visits an instance last visited at `last`, in milliseconds. */
    fun due(last: Long, now: Long): Boolean =
        last <= 0 || now < last || now - last >= REVISIT_MILLIS

    /** The identities a visit is running for, so two attaches do not make two. */
    private val running = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()

    /**
     * **This identity attached**: visit each instance it runs that is due
     * one, off the caller's thread. What could not be done goes to the
     * notes.
     */
    fun attached(context: Context, by: String) {
        visit(context.applicationContext, by, force = false) { lines ->
            lines.forEach { Gateway.front.note("· $it") }
        }
    }

    /**
     * **The Operator screen is looking**: visit every instance now, and
     * hand what could not be done to `then`, on the visit's own thread.
     */
    fun now(context: Context, by: String, then: (List<String>) -> Unit) {
        visit(context.applicationContext, by, force = true, then = then)
    }

    private fun visit(context: Context, by: String, force: Boolean, then: (List<String>) -> Unit) {
        val held = OperatorStore.instances(context, by).filter { it.at.isNotBlank() }
        if (held.isEmpty()) return
        if (!running.add(by)) return
        Thread {
            val failed = mutableListOf<String>()
            try {
                for (i in held) {
                    val clock = System.currentTimeMillis()
                    if (!force && !due(OperatorStore.visited(context, by, i.at), clock)) continue
                    failed += one(by, i)
                    OperatorStore.markVisited(context, by, i.at, clock)
                }
            } catch (e: Exception) {
                Diag.warn("upkeep.visit", "why" to (e.message ?: e.javaClass.simpleName))
            } finally {
                running.remove(by)
            }
            if (failed.isNotEmpty()) then(failed)
        }.start()
    }

    /**
     * One instance's visit: what could not be done, as lines. An instance
     * that was not reached is not a line: its machine may be off, which
     * its operator did or will hear of another way, and the next attach
     * tries again.
     */
    private fun one(by: String, i: OperatorStore.Instance): List<String> {
        val failed = mutableListOf<String>()
        val got = Provision.fetch(by, i.at).getOrElse {
            Diag.warn("upkeep.unreached", "at" to i.at, "why" to (it.message ?: "no answer"))
            return failed
        }
        val now = System.currentTimeMillis() / 1000

        // **its run, before it lapses** (§7): contiguous from where the
        // held one ends, which the instance says
        // **Only over a key this identity already signed for** [author,
        // 2026-11-28] ([Gateway.own]), so no token from the enrolment is
        // wanted and a device restored from its phrase renews too.
        if (owesRenewal(got.runEnds, now)) {
            val said = Gateway.renew(by, i.at, RUN, i.subnet, i.unassigned)
            // **what the instance then holds is what says it took**: the
            // lines are for a person, the run's end is the fact
            val after = Provision.fetch(by, i.at).getOrNull()?.runEnds ?: 0
            val took = after > got.runEnds
            Diag.event("upkeep.renewed", "at" to i.at, "from" to got.runEnds, "to" to after, "took" to took)
            if (!took) {
                failed += "${i.label}: its credentials run out soon and were not renewed: " +
                    (said.lastOrNull() ?: "no answer")
            }
        }

        // **who is in the horizon it serves** [author, 2026-11-04]:
        // idempotent, a row the node holds at a later revision changes
        // nothing
        val rows = Gateway.horizonRows(by)
        if (rows.isNotEmpty()) {
            Provision.assertHorizon(by, i.at, rows).fold(
                onSuccess = { p ->
                    Diag.event("upkeep.horizon", "at" to i.at, "taken" to p.taken, "of" to rows.size, "refused" to p.refused.size)
                },
                onFailure = { Diag.warn("upkeep.horizon", "at" to i.at, "why" to (it.message ?: "refused")) },
            )
        }

        // **its records, where they name another address than the one it
        // answers at** [bench, 2026-11-17]: each point keeps what it was
        // signed with but the address
        var anchorHandled = owesRenewal(got.runEnds, now)
        if (!i.unassigned) {
            val here = hostOf(i.at)
            val named = got.anchorPoints.mapNotNull { Provision.pointIp(it) }
            if (named.isNotEmpty() && here !in named) {
                val points = got.anchorPoints.mapNotNull { Provision.pointAt(it, here) }
                if (points.isNotEmpty()) {
                    val said = Gateway.readdress(by, i.at, points, i.subnet)
                    Diag.event("upkeep.readdress", "from" to named.joinToString(","), "to" to here, "said" to said.joinToString(" / "))
                    anchorHandled = true
                }
            }
        }

        // **its anchor entry, where the subtree moved beneath it**
        // (`infra-client-requirements.md` §4.4) [bench, 2026-11-30]: do not
        // wait up to 60 days for credential renewal to update the claimed
        // subtree size.
        if (!anchorHandled && owesAnchorResign(i.unassigned, got.anchorClaims, got.anchorSeqno, got.subtree)) {
            val (ok, said) = Gateway.resignAnchor(by, i.at, i.subnet, i.unassigned)
            Diag.event(
                "upkeep.anchor",
                "at" to i.at,
                "from" to (got.anchorClaims ?: -1L),
                "to" to got.subtree,
                "seqno" to ((got.anchorSeqno ?: 0) + 1),
                "ok" to ok,
            )
            if (!ok) {
                failed += "${i.label}: its anchor entry was not re-signed: $said"
            }
        }
        return failed
    }
}
