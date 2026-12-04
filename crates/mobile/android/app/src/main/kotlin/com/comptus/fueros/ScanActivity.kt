package com.comptus.fueros

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.SurfaceTexture
import android.os.Bundle
import android.view.Surface
import android.view.TextureView
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import uniffi.rhtn_shell.ScanCopy
import uniffi.rhtn_shell.ScanKind
import uniffi.rhtn_shell.scanClassify
import uniffi.rhtn_shell.scanClassifyText
import uniffi.rhtn_shell.scanCopy
import uniffi.rhtn_shell.scanDecodeHex

/**
 * **Universal QR code scanner and link intake** (`rhtn_shell::scan`): reads
 * one QR code (or pasted link / hex payload) and dispatches it to the
 * matching screen without asking the person to pick the kind of code ahead
 * of time.
 */
class ScanActivity : Activity() {
    private lateinit var by: String
    private lateinit var copy: ScanCopy
    private var camera: QrCamera? = null
    private var previewSurface: Surface? = null
    private var dispatched = false

    private lateinit var status: TextView
    private lateinit var previewHost: FrameLayout
    private lateinit var controls: LinearLayout

    private companion object {
        const val CAMERA_ASK = 1
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        by = intent.getStringExtra("by") ?: Identities.focused()
        copy = scanCopy()
        val g = Screen.gutter(this)

        val title = TextView(this).apply {
            text = copy.title
            textSize = 24f
            typeface = Type.bold
            setTextColor(Palette.now.ink)
        }
        val subtitle = TextView(this).apply {
            text = copy.subtitle
            textSize = 13f
            setTextColor(Palette.now.sub)
            setPadding(0, 8, 0, 16)
        }
        status = TextView(this).apply {
            textSize = 13f
            typeface = Type.mono
            setTextColor(Palette.now.sub)
            setPadding(0, 0, 0, 12)
        }
        controls = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }

        val tv = TextureView(this)
        tv.surfaceTextureListener = object : TextureView.SurfaceTextureListener {
            override fun onSurfaceTextureAvailable(st: SurfaceTexture, width: Int, height: Int) {
                st.setDefaultBufferSize(1280, 960)
                previewSurface = Surface(st)
                draw()
            }
            override fun onSurfaceTextureSizeChanged(st: SurfaceTexture, width: Int, height: Int) {}
            override fun onSurfaceTextureUpdated(st: SurfaceTexture) {}
            override fun onSurfaceTextureDestroyed(st: SurfaceTexture): Boolean {
                previewSurface?.release()
                previewSurface = null
                return true
            }
        }
        val full = resources.displayMetrics.widthPixels - 2 * g
        previewHost = FrameLayout(this).apply {
            setBackgroundColor(Palette.now.sunken)
            addView(tv, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, full * 3 / 4))
        }

        val paste = EditText(this).apply {
            hint = copy.pasteHint
            textSize = 13f
            typeface = Type.mono
        }
        val readPaste = Button(this).apply {
            text = copy.openButton
            setOnClickListener {
                val text = paste.text.toString().trim()
                if (text.isEmpty()) {
                    status.text = copy.emptyNotice
                } else {
                    val kind = scanClassifyText(text)
                    val raw = scanDecodeHex(text) ?: text.toByteArray(Charsets.UTF_8)
                    handleKind(kind, raw)
                }
            }
        }

        val body = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(g, g, g, g)
            addView(title)
            addView(subtitle)
            addView(status)
            addView(previewHost)
            addView(controls)
            addView(paste)
            addView(readPaste)
        }
        val root = ScrollView(this).apply { addView(body) }
        Screen.insetting(root)
        setContentView(root)
        draw()
    }

    override fun onDestroy() {
        super.onDestroy()
        camera?.close()
        camera = null
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        draw()
    }

    private fun held(permission: String) =
        checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun draw() {
        runOnUiThread {
            controls.removeAllViews()
            if (!held(Manifest.permission.CAMERA)) {
                previewHost.visibility = View.GONE
                controls.addView(
                    Button(this).apply {
                        text = copy.allowCamera
                        setOnClickListener {
                            requestPermissions(arrayOf(Manifest.permission.CAMERA), CAMERA_ASK)
                        }
                    },
                )
            } else {
                previewHost.visibility = View.VISIBLE
                startScan()
            }
        }
    }

    private fun startScan() {
        if (dispatched) return
        val surface = previewSurface ?: return
        val cam = camera ?: QrCamera(this).also { camera = it }
        cam.readOne(
            QrCamera.Facing.REAR,
            surface,
            "universal",
            { why -> runOnUiThread { status.text = "camera: $why" } },
        ) { bytes ->
            runOnUiThread {
                if (dispatched) return@runOnUiThread
                handleKind(scanClassify(bytes), bytes)
            }
        }?.let { why -> status.text = why }
    }

    private fun handleKind(kind: ScanKind, raw: ByteArray) {
        when (kind) {
            ScanKind.OFFERING -> {
                dispatched = true
                camera?.close()
                startActivity(
                    Intent(this, OfferingActivity::class.java)
                        .putExtra("by", by)
                        .putExtra("offering", String(raw, Charsets.UTF_8).trim()),
                )
                finish()
            }
            ScanKind.INVITATION -> {
                dispatched = true
                camera?.close()
                startActivity(
                    Intent(this, InviteActivity::class.java)
                        .putExtra("by", by)
                        .putExtra("invitation", String(raw, Charsets.UTF_8).trim()),
                )
                finish()
            }
            ScanKind.PAIRING_OFFER -> {
                dispatched = true
                camera?.close()
                startActivity(
                    Intent(this, PairingActivity::class.java)
                        .putExtra("by", by)
                        .putExtra("code", raw),
                )
                finish()
            }
            ScanKind.CEREMONY -> {
                dispatched = true
                camera?.close()
                startActivity(
                    Intent(this, MeetActivity::class.java)
                        .putExtra("by", by),
                )
                finish()
            }
            ScanKind.INTAKE -> {
                dispatched = true
                camera?.close()
                camera = null
                status.text = copy.readingNotice
                Thread {
                    val said = Gateway.takeIntake(by, raw)
                    Model.refreshHere(
                        setOf(
                            uniffi.rhtn_model.Noun.SUBNETS,
                            uniffi.rhtn_model.Noun.PROFILES,
                            uniffi.rhtn_model.Noun.CONNECTION,
                        ),
                    )
                    runOnUiThread {
                        status.text = said
                        offerScanAgain()
                    }
                }.start()
            }
            ScanKind.RESOURCE -> {
                val parsed = uniffi.rhtn_shell.richParseResourceLink(String(raw, Charsets.UTF_8).trim())
                if (parsed != null) {
                    dispatched = true
                    camera?.close()
                    RichMedia.openResourceLink(this, by, parsed)
                    finish()
                } else {
                    dispatched = true
                    camera?.close()
                    camera = null
                    status.text = copy.unknownNotice
                    offerScanAgain()
                }
            }
            ScanKind.UNKNOWN -> {
                dispatched = true
                camera?.close()
                camera = null
                status.text = copy.unknownNotice
                offerScanAgain()
            }
        }
    }

    private fun offerScanAgain() {
        controls.removeAllViews()
        controls.addView(
            Button(this).apply {
                text = copy.scanAgain
                setOnClickListener {
                    dispatched = false
                    status.text = ""
                    draw()
                }
            },
        )
    }
}
