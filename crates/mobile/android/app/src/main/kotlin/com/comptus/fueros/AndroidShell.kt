package com.comptus.fueros

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import uniffi.rhtn_ffi.Ask
import uniffi.rhtn_ffi.Camera
import uniffi.rhtn_ffi.Clock
import uniffi.rhtn_ffi.Custody
import uniffi.rhtn_ffi.Diagnostics
import uniffi.rhtn_ffi.Notices
import uniffi.rhtn_ffi.Operator
import uniffi.rhtn_ffi.Platform
import uniffi.rhtn_ffi.Random
import uniffi.rhtn_ffi.Storage
import uniffi.rhtn_ffi.Told
import timber.log.Timber

/**
 * The platform the kernel runs on, as this device provides it: the two
 * cameras, the clock, the randomness, the person, the notices, the storage
 * and this device's own custody of its seeds.
 *
 * **Capture and the operator's question are real here** — the selfie
 * camera opens on the first prompt and on every continuity probe, and a
 * question reaches the person through [Consent] unless the brief they
 * accepted already answers it. The comment that stood here said neither
 * existed, from the slice before the ceremony was built. Storage is the
 * application's private files directory; the kernel's state file names
 * contain no path.
 */
class AndroidShell(
    context: Context,
    /**
     * **Which identity's storage this shell reads and writes** — the
     * directory under [Wipe.KERNEL_DIR] an identity's own files live in,
     * or null for the one that holds the top level ([Identities]).
     *
     * **Two kernels over one directory would each overwrite the other's
     * archive**, which is why a device holding several identities gives
     * each its own. The identity held before that model keeps the top
     * level and nothing was moved: a migration that relocated an archive
     * would be a destructive step at the one moment there is nothing to
     * fall back on.
     *
     * The index, the active choice and the provision blob are the
     * device's rather than an identity's, so they stay at the top level
     * and are read through a shell with no scope.
     */
    private val scope: String? = null,
) : Camera, Clock, Random, Operator, Notices, Storage, Custody, Diagnostics {

    /** The application's context whatever was passed: a shell is held
     *  statically ([Gateway.shell]), where a screen would be kept alive
     *  past its own end. */
    private val appContext: Context = context.applicationContext

    /** An asset's bytes, or none where the app ships without it. */
    fun asset(name: String): ByteArray =
        runCatching { appContext.assets.open(name).use { it.readBytes() } }.getOrDefault(ByteArray(0))


    private val dir: File = File(appContext.filesDir, Wipe.KERNEL_DIR)
        .let { if (scope == null) it else File(it, scope) }
        .apply { mkdirs() }
    private val rng = SecureRandom()

    // D4: one frame of the counterparty per prompt, on the selfie camera.
    // The camera opens on the first prompt of the sequence and the meeting
    // closes it via [FaceCaptureHolder.release]; an empty frame is a capture
    // that did not happen, which the kernel's template-length check fails
    // rather than seals.
    override fun capture(ask: Ask): ByteArray {
        val cam = FaceCaptureHolder.acquire { FaceCamera(appContext) }
        // **a camera that will not open is asked again**: the selfie
        // camera the exchange just closed can still be held when the first
        // prompt arrives, and the platform says "disabled by policy" or
        // "in use" for that moment (GXV, 2026-10-11). Three tries, then
        // an empty frame, which the kernel treats as a capture that did
        // not happen.
        var why = cam.open()
        var tries = 1
        while (why != null && tries < 3) {
            Diag.warn("camera", "which" to "face", "op" to "open", "try" to tries, "error" to why)
            Thread.sleep(700)
            why = cam.open()
            tries += 1
        }
        why?.let { Timber.w("face camera: %s", it) }
        return cam.frame()
    }

    /** A frame with nothing asked of the person: the continuity loop's
     *  probe (design §7.5). **The probe opens the camera too** [bench,
     *  2026-10-24]: the hold's prompts fall at random through the window
     *  and the first one fell 18 s into a 30 s window on GXV, so with the
     *  camera opening on prompts alone every probe before it was an empty
     *  frame and an absent face (run 1bd1c15-a5-1). Design §7.1 item 5 has
     *  the camera holding the counterparty present throughout. A frame it
     *  cannot give once open is an absent face, which is what the loop is
     *  there to notice. */
    override fun probe(): ByteArray {
        val cam = FaceCaptureHolder.acquire { FaceCamera(appContext) }
        cam.open()?.let { Timber.w("face camera (probe): %s", it) }
        return cam.frame()
    }

    /** The meeting is over: give the camera back. Releases the process-wide
     *  [FaceCaptureHolder] regardless of which scoped [AndroidShell] opened it. */
    fun endCapture() {
        FaceCaptureHolder.release()
    }

    override fun nowMs(): ULong = System.currentTimeMillis().toULong()
    override fun waitMs(ms: ULong) = Thread.sleep(ms.toLong())

    override fun fill(n: UInt): ByteArray = ByteArray(n.toInt()).also { rng.nextBytes(it) }

    // the person is asked, on whatever screen is foreground; a question
    // nobody is shown is answered no (`light-client-requirements.md` §1.4).
    // The ceremony's one question, whether to start it, is the brief's
    // Accept (D1.5, where every decision is front-loaded): a meeting whose
    // brief the person accepted answers the kernel yes without asking twice
    override fun ask(question: String): Boolean {
        if (Ceremony.meet()?.briefAcknowledged() == true) return true
        return Consent.ask(question)
    }

    // a notice has an audience, and the kernel knows which: a query about
    // this person belongs on the ceremony they are standing in (design
    // §7.4.2), the rest on the conversation's notice line.  Logged as well,
    // because a notice nobody was looking at is still evidence
    override fun told(notice: Told) {
        Timber.i("notice: %s", notice::class.simpleName)
        Ceremony.told(notice)
    }

    // **The kernel seals what it persists; this shell keeps the key**
    // (`light-client-requirements.md` §9).  What arrives through this seam
    // is sealed already, so it is stored as written; what leaves goes back
    // as written, except files this shell Keystore-wrapped before the
    // kernel sealed its own — those still open here, so a device from
    // before the seam reads on.  The shell's cryptography is custody
    // alone: the storage key, and its own small secrets (the seeds), are
    // wrapped under an Android Keystore key that **never enters this
    // process** — hardware-backed where the device has one, and not
    // recoverable from a backup or from the app's files on their own.
    override fun read(name: String): ByteArray? {
        val f = File(dir, name)
        if (!f.isFile) {
            Diag.event("storage", "op" to "read", "name" to name, "bytes" to 0, "ok" to false)
            return null
        }
        val whole = f.readBytes()
        // written by this shell before the kernel sealed, or by [seal]:
        // Keystore-wrapped, and opened here.  Anything else is the
        // kernel's, as written; a wrapped blob that fails to open falls
        // through as bytes the kernel will refuse for what they are
        val out = unwrap(whole) ?: whole
        Diag.event("storage", "op" to "read", "name" to name, "bytes" to out.size, "ok" to true)
        return out
    }

    // the name, the size and whether it landed: never the bytes, which
    // are the kernel's sealed state
    override fun write(name: String, bytes: ByteArray): Boolean {
        val ok = land(name, bytes)
        Diag.event("storage", "op" to "write", "name" to name, "bytes" to bytes.size, "ok" to ok)
        return ok
    }

    /** The kernel's storage key, where one is kept (`Custody`). */
    override fun key(): ByteArray? {
        val k = unseal(CUSTODY)?.takeIf { it.size == 32 }
        Diag.event("custody", "op" to "key", "present" to (k != null))
        return k
    }

    /** Keep the key the kernel minted, wrapped under the Keystore. */
    override fun keep(key: ByteArray): Boolean {
        val ok = seal(CUSTODY, key)
        Diag.event("custody", "op" to "keep", "ok" to ok)
        return ok
    }

    /** This platform keeps keys; unsealed is for platforms that cannot. */
    override fun unsealed(): Boolean = false

    /** The field-test build's diagnostic lines (`Robot/field-test-diagnostics.md`):
     *  one JSON object each, rendered by the kernel, queued to the run's
     *  file by [Diag] without waiting on the disk. A releasable build
     *  calls this never, and its [Diag] has no sink in any case. */
    override fun event(line: String) = Diag.kernel(line)

    /** Write `bytes` under `name` Keystore-wrapped: the shell's own secrets. */
    fun seal(name: String, bytes: ByteArray): Boolean {
        return try {
            val cipher = Cipher.getInstance(TRANSFORM)
            cipher.init(Cipher.ENCRYPT_MODE, atRestKey())
            land(name, cipher.iv + cipher.doFinal(bytes))
        } catch (_: Exception) {
            false
        }
    }

    // **Appends and ranged reads, for what accumulates a record at a
    // time**: an identity's threads (`rhtn_ffi::threads`), each record
    // sealed by the kernel before it arrives, so it is written as it came
    // and read back as it lies, with no wrapping of this shell's.
    override fun append(name: String, bytes: ByteArray): Boolean = runCatching {
        val f = File(dir, name)
        f.parentFile?.mkdirs()
        java.io.FileOutputStream(f, true).use { it.write(bytes); it.fd.sync() }
        true
    }.getOrDefault(false)

    override fun size(name: String): ULong = File(dir, name).let { if (it.isFile) it.length().toULong() else 0uL }

    override fun readAt(name: String, at: ULong, len: UInt): ByteArray? = runCatching {
        java.io.RandomAccessFile(File(dir, name), "r").use { r ->
            val (from, count) = at.toLong() to len.toInt()
            if (from < 0 || count < 0 || from + count > r.length()) return@runCatching null
            r.seek(from)
            ByteArray(count).also { r.readFully(it) }
        }
    }.getOrNull()

    /**
     * **Forget what [seal] wrote**, which a rotation's prior seeds need:
     * they are the one thing held across a rotation that must not linger
     * once it is done (design §23.3 keeps a seed off every wire; keeping a
     * superseded one on disk afterwards would be the same mistake at
     * rest).
     *
     * Whether nothing is there now, which is true where there never was.
     */
    fun forget(name: String): Boolean {
        val f = File(dir, name)
        return !f.isFile || f.delete()
    }

    /** What [seal] wrote under `name`, or nothing. */
    fun unseal(name: String): ByteArray? {
        val f = File(dir, name)
        if (!f.isFile) return null
        return unwrap(f.readBytes())
    }

    private fun unwrap(whole: ByteArray): ByteArray? {
        return try {
            if (whole.size <= IV_BYTES) return null
            val cipher = Cipher.getInstance(TRANSFORM)
            cipher.init(
                Cipher.DECRYPT_MODE,
                atRestKey(),
                GCMParameterSpec(TAG_BITS, whole, 0, IV_BYTES),
            )
            cipher.doFinal(whole, IV_BYTES, whole.size - IV_BYTES)
        } catch (_: Exception) {
            null
        }
    }

    /**
     * Write whole or not at all: the bytes land in a temporary file of
     * their own and are renamed over `name`, so a reader never sees half
     * a state. **A temporary file per write, not per name**: two writes
     * of one name in flight together — which the kernel no longer issues,
     * and which this shell must survive anyway — would otherwise share
     * the file, interleave in it, and the second's rename find it gone
     * [2026-10-06, on the bench].
     */
    private fun land(name: String, bytes: ByteArray): Boolean {
        return try {
            // a name may be one directory down, as the threads' are
            // (`dm/index`): the sibling is made beside the file it becomes
            val f = File(dir, name)
            f.parentFile?.mkdirs()
            val tmp = File.createTempFile("${f.name}.", ".tmp", f.parentFile ?: dir)
            try {
                // flushed before the rename, or a crash can leave the new
                // name pointing at bytes that never reached the disk
                java.io.FileOutputStream(tmp).use { it.write(bytes); it.fd.sync() }
                tmp.renameTo(f)
            } finally {
                // a rename that went leaves nothing here; one that did
                // not leaves a file that would otherwise outlive the attempt
                tmp.delete()
            }
        } catch (_: Exception) {
            false
        }
    }

    /** The at-rest key, made once and thereafter only referred to. */
    private fun atRestKey(): SecretKey {
        val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (ks.getEntry(KEY_ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        gen.init(
            KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return gen.generateKey()
    }

    companion object {
        /** Release the active D4 face camera across all [AndroidShell]
         *  instances ([FaceCaptureHolder]). */
        fun endCapture() = FaceCaptureHolder.release()

        /** The name the wrapped storage key is kept under. */
        private const val CUSTODY = "custody"
        /** Android's own key store provider. */
        private const val KEYSTORE = "AndroidKeyStore"
        /** The alias of the key that wraps the kernel's storage key. */
        private const val KEY_ALIAS = "fueros.kernel.at-rest"
        /** The wrapping transform. */
        private const val TRANSFORM = "AES/GCM/NoPadding"
        /** The nonce's length, as GCM wants it. */
        private const val IV_BYTES = 12
        /** The tag's length in bits. */
        private const val TAG_BITS = 128
    }
}

/**
 * Process-wide owner of the single physical selfie camera used for D4
 * capture and continuity probes.
 *
 * **Shared across all [AndroidShell] instances** [bench, 2026-11-30]:
 * [Attachments.bringUp] stores an unscoped device shell in [Gateway.shell],
 * whereas each loaded identity receives its own scoped
 * `AndroidShell(app, scope)` in [Identities]. Keeping `face` as an instance
 * field meant `Gateway.shell?.endCapture()` always closed `null`, leaving
 * the scoped shell's `FaceCamera` streaming Camera ID 1 forever after every
 * ceremony — draining battery and causing the next ceremony's rear QR scan
 * to fail with `Too many cameras already open, cannot open camera "0"` on
 * single-camera HAL hardware (4VC).
 */
internal object FaceCaptureHolder {
    interface FaceHandle {
        fun open(): String?
        fun frame(): ByteArray
        fun close()
    }

    private val lock = Any()
    private var active: FaceHandle? = null

    fun acquire(factory: () -> FaceHandle): FaceHandle = synchronized(lock) {
        active ?: factory().also { active = it }
    }

    fun release() {
        val h = synchronized(lock) {
            active.also { active = null }
        }
        h?.close()
    }
}

/**
 * The platform, from the shell the caller already holds.
 *
 * The kernel reads its own provision and seeds through one before it starts,
 * and one shell answering every interface is one answer per question.
 */
fun platformOf(shell: AndroidShell): Platform {
    // **the engine's models ride as assets** (design §22.2: YuNet and
    // SFace, Apache-2.0): absent, the kernel runs its stand-in and
    // recognises nobody, and the log says which
    val yunet = shell.asset("yunet.onnx")
    val sface = shell.asset("sface.onnx")
    Diag.event("shell.engine", "yunet" to yunet.size, "sface" to sface.size)
    return Platform(
        shell, shell, shell, shell, shell, shell, shell, shell,
        yunet, sface, FaceCamera.WIDTH.toUInt(), FaceCamera.HEIGHT.toUInt(),
    )
}
