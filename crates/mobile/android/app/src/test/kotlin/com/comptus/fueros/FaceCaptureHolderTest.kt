package com.comptus.fueros

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Test

/**
 * Process-wide ownership of the D4 face camera ([FaceCaptureHolder]):
 * scoped per-identity [AndroidShell] instances and ceremony teardown share
 * the one physical selfie camera [bench, 2026-11-30].
 */
class FaceCaptureHolderTest {

    private class FakeFaceHandle : FaceCaptureHolder.FaceHandle {
        var closes = 0
        override fun open(): String? = null
        override fun frame(): ByteArray = ByteArray(4)
        override fun close() {
            closes += 1
        }
    }

    @After
    fun tearDown() {
        AndroidShell.endCapture()
    }

    @Test
    fun endCapture_closes_handle_acquired_by_any_shell_and_is_idempotent() {
        var created = 0
        val first = FaceCaptureHolder.acquire {
            created += 1
            FakeFaceHandle()
        } as FakeFaceHandle
        val same = FaceCaptureHolder.acquire {
            created += 1
            FakeFaceHandle()
        }

        assertSame("subsequent acquire reuses the active handle", first, same)
        assertEquals(1, created)

        AndroidShell.endCapture()
        assertEquals("endCapture closes the acquired handle", 1, first.closes)

        AndroidShell.endCapture()
        assertEquals("second endCapture does not close twice", 1, first.closes)

        val next = FaceCaptureHolder.acquire {
            created += 1
            FakeFaceHandle()
        } as FakeFaceHandle
        assertNotSame("next ceremony gets a fresh handle", first, next)
        assertEquals(2, created)
    }
}
