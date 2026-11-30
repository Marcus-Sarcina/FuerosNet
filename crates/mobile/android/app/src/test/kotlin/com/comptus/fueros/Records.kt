package com.comptus.fueros

import uniffi.rhtn_model.PageShape
import uniffi.rhtn_model.ResourceAnswer
import uniffi.rhtn_model.ResourcePage
import uniffi.rhtn_model.UtilityAsk

/**
 * **The model's answer records, as these tests build them**
 * (`rhtn_model::ResourcePage`, `UtilityAsk`, `ResourceAnswer`): the
 * generated records take every field in their own order and have no
 * defaults, so a test names what it is about and these fill the rest as
 * the shell's own copies of them used to.
 */
internal fun testPage(
    httpStatus: Int,
    media: String?,
    charset: String?,
    shape: PageShape,
    body: ByteArray,
    policy: String? = null,
    runsScript: Boolean = false,
): ResourcePage = ResourcePage(httpStatus.toUInt(), media, charset, shape, policy, runsScript, body)

internal fun testAsk(
    id: ULong,
    utility: String,
    purpose: String,
    retention: String,
    resource: String,
    node: String,
    payload: ByteArray?,
    precision: Int?,
    media: List<String>,
    channel: String?,
    seconds: ULong?,
): UtilityAsk = UtilityAsk(
    id, utility, purpose, retention, keyhash(resource), keyhash(node),
    payload, precision?.toUByte(), media, channel, seconds,
)

internal fun testAnswered(
    status: ULong,
    page: ResourcePage?,
    unreadable: String?,
    ask: UtilityAsk? = null,
): ResourceAnswer = ResourceAnswer(status, page, unreadable, ask)

/** A keyhash from hex, or one of a repeated byte where the test gave no hex. */
private fun keyhash(hex: String): ByteArray =
    if (hex.length == 64 && hex.all { it in "0123456789abcdef" }) {
        ByteArray(32) { hex.substring(it * 2, it * 2 + 2).toInt(16).toByte() }
    } else {
        ByteArray(32) { hex.hashCode().toByte() }
    }
