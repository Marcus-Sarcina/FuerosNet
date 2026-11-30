package com.comptus.fueros

import uniffi.rhtn_shell.frameDelivery
import uniffi.rhtn_shell.frameSheet
import uniffi.rhtn_shell.frameStyled
import uniffi.rhtn_model.ResourcePage as Page
import uniffi.rhtn_model.ResourceAnswer
import uniffi.rhtn_model.UtilityAsk
import uniffi.rhtn_shell.Showing
import uniffi.rhtn_shell.frameAsking
import uniffi.rhtn_shell.frameProvenance
import uniffi.rhtn_shell.frameRuns
import uniffi.rhtn_shell.frameSaid
import uniffi.rhtn_shell.frameScriptAsks
import uniffi.rhtn_shell.frameShowing

/**
 * **What a resource's page may do, and what the person is told of it**
 * — the pure part, so a test can hold it (`light-client-requirements.md`
 * §8; the screens sheet's F; the frame policy settled 2026-10-28 and
 * relaxed by the author on 2026-11-15).
 *
 * **The argument is the node pages' argument**, and what it forbids is
 * narrower than the first policy drew it. [NodePageActivity] frames the
 * node's own pages with no script, no bridge and one origin, because a
 * seized node serving a hostile page must reach nothing on the device
 * that still holds the seed (design §18.1, §23.3), and the node cannot
 * assert that isolation, being the party it is against. A resource is
 * somebody else's code by exactly that argument. **What the argument
 * forbids is reach into this device**: a bridge into this app, the
 * device's files, another resource. It does not forbid a page running
 * code against its own resource, keeping its own state, or asking its
 * own resource for more — and the first policy forbade those because
 * their cost was taken to be nil, which for an application of any size
 * it is not.
 *
 * **The policy** [author, 2026-11-15]:
 *
 *  - **An origin of its own.** The shell mints one per resource
 *    ([Frames.origin]), a name no network resolves: the page is
 *    same-origin with its own resource and nothing else, and its storage
 *    is its own.
 *  - **The same resource, and nothing else.** Every load and navigation
 *    inside that origin is carried by this screen through the kernel and
 *    the node that served the page — a `GET` as the engine asks for it,
 *    a request with a body through the one object below — and every
 *    other one is answered with nothing. The kernel stays the only
 *    network, and sees every exchange.
 *  - **Script by declaration and consent.** A page runs code only where
 *    its own `content-security-policy` names `script-src` — the
 *    resource's declaration, read by the kernel and handed to the engine
 *    to enforce — and the person has allowed it for that resource, asked
 *    once and remembered ([Frames.scriptAllowed]). A page that declares
 *    nothing runs nothing, whatever its markup carries.
 *  - **One object, no bridge.** A page that runs is given
 *    `rhtn.request` ([Engine]): a request to the same resource and nothing else.
 *    Nothing of this app is published into it.
 *  - **Storage of its own, kept.** What a page stores under its origin
 *    outlives the screen and belongs to that resource; forgetting the
 *    resource wipes it ([Frames.forget]).
 *  - **No local reach.** File and content access off, both file-URL
 *    escapes off, geolocation off: what a resource may ask of the
 *    device it asks as a typed ask (§8.1), and never from a page.
 *
 * **What the declared type decides, and what nothing decides.** The
 * kernel reads the one declared media type ([PageShape]); a page is
 * `text/html`, text is `text/plain`, and everything else — including
 * anything undeclared — is named to the person rather than rendered.
 * **Nothing is sniffed.** A body inspected to find out what it is arrives
 * as something nobody agreed to look at.
 *
 * **And the author's styling ruling** [author, 2026-10-27]: *what the
 * resource has not styled for itself, the application styles to match*.
 * So [styled] puts this app's own sheet **before** the page's own markup,
 * where the page's rules win on any property it sets and the app's hold
 * everywhere it does not.
 */
object ResourcePage {

    // **the sheet is `rhtn_shell::frame`'s**, as every shell's is
    val SHEET: String = frameSheet()

    /**
     * The page as the frame loads it: this app's sheet, then the
     * resource's own markup unaltered.
     *
     * **The markup is not rewritten.** A client that edited somebody
     * else's document to make it safe would be asserting it understood
     * the document; the frame's refusals do not depend on understanding
     * it at all.
     */
    fun styled(markup: String): String = frameStyled(markup)

    // **The page policy is `rhtn_shell::frame`'s** [author, 2026-11-29]:
    // what an answer comes to on the screen, whether a page's code runs,
    // and every sentence said of either. Each is named here as the screen
    // has always called it.

    /** Where a page came from, beneath it. */
    fun provenance(resource: String, node: String): String = frameProvenance(resource, node)

    /** What the frame says it is, beneath the page. */
    fun frameSays(script: Boolean): String = uniffi.rhtn_shell.frameSays(script)

    /** The question a page that runs code is put with, once per resource. */
    val SCRIPT_ASKS: String = frameScriptAsks()

    fun delivery(status: ULong): String = frameDelivery(status)

    /** A resource's ask, put to the person in its own words. */
    fun asking(a: UtilityAsk): String = frameAsking(a)

    /** What a first answer comes to on the screen. */
    fun showing(a: ResourceAnswer?): Showing = frameShowing(a)

    /** Whether a page's code runs: null where the person has not been asked. */
    fun runs(page: Page, allowed: Boolean?): Boolean? = frameRuns(page, allowed)

    /** What an answer that is not shown is, said to the person. */
    fun said(p: Page): String = frameSaid(p)
}
