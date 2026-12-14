package com.tinyandr.smsbridge.client.data

import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.SimInfo
import org.json.JSONArray
import org.json.JSONObject

/**
 * `phones.health_json` payload — the last `/v1/health` snapshot, cached so the UI
 * can show battery / SIM / liveness without touching the network first.
 */
object HealthJson {
    fun encode(info: HealthInfo): String {
        val sims = JSONArray()
        for (sim in info.sims) {
            sims.put(
                JSONObject().apply {
                    put("slot", sim.slot)
                    put("sub_id", sim.subId)
                    put("carrier", sim.carrier)
                    put("number", sim.number)
                },
            )
        }
        return JSONObject().apply {
            put("model", info.model)
            put("android", info.android)
            put("sdk", info.sdk)
            put("app_version", info.appVersion)
            put("battery", info.battery)
            put("charging", info.charging)
            put("uptime_s", info.uptimeS)
            put("paired_clients", info.pairedClients)
            put("pending_events", info.pendingEvents)
            put("latest_seq", info.latestSeq)
            put("server_time", info.serverTime)
            put("verification_code_blocked", info.verificationCodeBlocked)
            put("fetched_at", info.fetchedAt)
            put("sims", sims)
        }.toString()
    }

    fun decode(json: String?): HealthInfo? {
        if (json.isNullOrBlank()) return null
        return try {
            val root = JSONObject(json)
            val sims = ArrayList<SimInfo>()
            val array = root.optJSONArray("sims")
            if (array != null) {
                for (i in 0 until array.length()) {
                    val sim = array.optJSONObject(i) ?: continue
                    sims += SimInfo(
                        slot = sim.optInt("slot", -1),
                        subId = sim.optInt("sub_id", 0),
                        carrier = sim.optString("carrier", ""),
                        number = sim.optString("number", ""),
                    )
                }
            }
            HealthInfo(
                model = root.optString("model", ""),
                android = root.optString("android", ""),
                sdk = root.optInt("sdk", 0),
                appVersion = root.optString("app_version", ""),
                battery = root.optInt("battery", -1),
                charging = root.optBoolean("charging", false),
                uptimeS = root.optLong("uptime_s", 0),
                pairedClients = root.optInt("paired_clients", 0),
                pendingEvents = root.optInt("pending_events", 0),
                latestSeq = root.optLong("latest_seq", 0),
                serverTime = root.optLong("server_time", 0),
                verificationCodeBlocked = root.optBoolean("verification_code_blocked", false),
                sims = sims,
                fetchedAt = root.optLong("fetched_at", 0),
            )
        } catch (_: Exception) {
            null
        }
    }
}
