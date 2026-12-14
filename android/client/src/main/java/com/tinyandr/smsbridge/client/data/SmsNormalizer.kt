package com.tinyandr.smsbridge.client.data

import com.tinyandr.smsbridge.client.model.SmsMessage
import com.tinyandr.smsbridge.client.model.SmsRow

/**
 * `normalize(row)` from the Windows client (`windows-rust/src/sync.rs`), with the
 * defaults a JSON row would have been repaired with there:
 *
 *  · a blank `type` is `inbox`;
 *  · missing `slot` / `sub_id` arrive as `-1` / `0` from the wire (the model
 *    already gives them numbers, so nothing is clamped here);
 *  · text fields keep their value exactly (the phone's body is never edited);
 *  · [SmsMessage.seen] is local-only and always starts `false`.
 *
 * Pure Kotlin so it can be unit-tested on the JVM.
 */
object SmsNormalizer {
    fun normalize(phoneId: String, row: SmsRow): SmsMessage = SmsMessage(
        phoneId = phoneId,
        id = row.id,
        address = row.address,
        body = row.body,
        date = row.date,
        type = row.type.ifBlank { "inbox" },
        slot = row.slot,
        subId = row.subId,
        carrier = row.carrier,
        simNumber = row.simNumber,
        read = row.read,
        seen = false,
    )

    fun normalize(phoneId: String, rows: List<SmsRow>): List<SmsMessage> =
        rows.map { normalize(phoneId, it) }
}
