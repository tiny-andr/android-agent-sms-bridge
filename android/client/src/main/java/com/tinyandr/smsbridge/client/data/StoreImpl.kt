package com.tinyandr.smsbridge.client.data

import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import com.tinyandr.smsbridge.client.model.HealthInfo
import com.tinyandr.smsbridge.client.model.PhoneDevice
import com.tinyandr.smsbridge.client.model.Settings
import com.tinyandr.smsbridge.client.model.SmsMessage

/**
 * SQLite + SharedPreferences implementation of [ClientStore].
 *
 * Everything here is synchronous: the repository calls it from
 * `Dispatchers.IO`. The pairing token is only ever written sealed
 * ([TokenCipher]); [tokenOf] returns `""` when the seal can no longer be opened.
 */
class StoreImpl(context: Context) : ClientStore {

    private val cipher = TokenCipher()
    private val dbHelper = Helper(context.applicationContext)
    private val prefs = context.applicationContext
        .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    // ------------------------------------------------------------------ phones

    override fun listPhones(): List<PhoneDevice> =
        dbHelper.readableDatabase
            .query(PHONES, null, null, null, null, null, "$CREATED_AT ASC")
            .use { cursor ->
                buildList {
                    while (cursor.moveToNext()) add(readPhone(cursor))
                }
            }

    override fun getPhone(id: String): PhoneDevice? =
        dbHelper.readableDatabase
            .query(PHONES, null, "$ID = ?", arrayOf(id), null, null, null)
            .use { if (it.moveToFirst()) readPhone(it) else null }

    override fun savePhone(phone: PhoneDevice, token: String?) {
        val values = phoneValues(phone)
        if (token != null) {
            values.put(TOKEN_ENC, if (token.isEmpty()) "" else cipher.seal(token))
        }
        val db = dbHelper.writableDatabase
        // Preserve the stored token on a plain update: a blind INSERT OR REPLACE
        // would delete the row first and null the sealed token.
        val updated = db.update(PHONES, values, "$ID = ?", arrayOf(phone.id))
        if (updated == 0) {
            db.insertWithOnConflict(PHONES, null, values, SQLiteDatabase.CONFLICT_REPLACE)
        }
    }

    override fun removePhone(id: String) {
        val db = dbHelper.writableDatabase
        db.beginTransaction()
        try {
            db.delete(PHONES, "$ID = ?", arrayOf(id))
            db.delete(MESSAGES, "$PHONE_ID = ?", arrayOf(id))
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
    }

    override fun tokenOf(id: String): String {
        val sealed = dbHelper.readableDatabase
            .query(PHONES, arrayOf(TOKEN_ENC), "$ID = ?", arrayOf(id), null, null, null)
            .use { if (it.moveToFirst()) it.getStringOrNull(0) else null }
        return cipher.open(sealed ?: "")
    }

    override fun setHealth(id: String, health: HealthInfo?) {
        val values = ContentValues().apply {
            if (health == null) putNull(HEALTH_JSON) else put(HEALTH_JSON, HealthJson.encode(health))
        }
        dbHelper.writableDatabase.update(PHONES, values, "$ID = ?", arrayOf(id))
    }

    override fun setSyncResult(
        id: String,
        lastSmsId: Long,
        lastSyncAt: Long,
        lastError: String,
        authError: Boolean,
    ) {
        val values = ContentValues().apply {
            put(LAST_SMS_ID, lastSmsId)
            put(LAST_SYNC_AT, lastSyncAt)
            put(LAST_ERROR, lastError)
            put(AUTH_ERROR, if (authError) 1 else 0)
        }
        dbHelper.writableDatabase.update(PHONES, values, "$ID = ?", arrayOf(id))
    }

    // ---------------------------------------------------------------- messages

    override fun upsertMessages(phoneId: String, rows: List<SmsMessage>): UpsertResult {
        val unique = LinkedHashMap<Long, SmsMessage>()
        for (row in rows) unique[row.id] = row
        if (unique.isEmpty()) return UpsertResult(0, 0, countMessages(phoneId))

        val db = dbHelper.writableDatabase
        var added = 0
        var updated = 0
        db.beginTransaction()
        try {
            for (row in unique.values) {
                val previous = cachedContent(db, phoneId, row.id)
                if (previous == null) {
                    db.insertWithOnConflict(
                        MESSAGES,
                        null,
                        messageValues(phoneId, row, seen = false),
                        SQLiteDatabase.CONFLICT_REPLACE,
                    )
                    added++
                } else if (previous != CachedContent.of(row)) {
                    db.update(
                        MESSAGES,
                        messageContentValues(row),
                        "$PHONE_ID = ? AND $ID = ?",
                        arrayOf(phoneId, row.id.toString()),
                    )
                    updated++
                }
            }
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
        return UpsertResult(added, updated, countMessages(phoneId))
    }

    override fun messages(phoneId: String?, limit: Int): List<SmsMessage> {
        val where = if (phoneId == null) null else "$PHONE_ID = ?"
        val args = if (phoneId == null) null else arrayOf(phoneId)
        return dbHelper.readableDatabase.query(
            MESSAGES,
            null,
            where,
            args,
            null,
            null,
            "$DATE DESC, $ID DESC",
            limit.takeIf { it > 0 }?.toString(),
        ).use { readMessages(it) }
    }

    override fun messagesFor(phoneId: String?, address: String, limit: Int): List<SmsMessage> {
        val scope = buildString {
            append("$ADDRESS = ?")
            if (phoneId != null) append(" AND $PHONE_ID = ?")
        }
        val args = if (phoneId == null) arrayOf(address) else arrayOf(address, phoneId)
        // Take the newest [limit] rows, then return them chronologically.
        val sql = buildString {
            append("SELECT * FROM (SELECT * FROM $MESSAGES WHERE $scope")
            append(" ORDER BY $DATE DESC, $ID DESC")
            if (limit > 0) append(" LIMIT $limit")
            append(") ORDER BY $DATE ASC, $ID ASC")
        }
        return dbHelper.readableDatabase.rawQuery(sql, args).use { readMessages(it) }
    }

    override fun markSeen(phoneId: String?, address: String): Int {
        val where = buildString {
            append("$ADDRESS = ? AND $SEEN = 0")
            if (phoneId != null) append(" AND $PHONE_ID = ?")
        }
        val args = if (phoneId == null) arrayOf(address) else arrayOf(address, phoneId)
        val values = ContentValues().apply { put(SEEN, 1) }
        return dbHelper.writableDatabase.update(MESSAGES, values, where, args)
    }

    override fun markAllSeen(phoneId: String?): Int {
        val values = ContentValues().apply { put(SEEN, 1) }
        val where = if (phoneId == null) "$SEEN = 0" else "$SEEN = 0 AND $PHONE_ID = ?"
        val args = if (phoneId == null) null else arrayOf(phoneId)
        return dbHelper.writableDatabase.update(MESSAGES, values, where, args)
    }

    override fun clearMessages(phoneId: String?) {
        val db = dbHelper.writableDatabase
        if (phoneId == null) db.delete(MESSAGES, null, null)
        else db.delete(MESSAGES, "$PHONE_ID = ?", arrayOf(phoneId))
    }

    override fun prune(keepDays: Int): Int {
        if (keepDays <= 0) return 0
        val cutoff = System.currentTimeMillis() - keepDays * DAY_MS
        return dbHelper.writableDatabase.delete(MESSAGES, "$DATE < ?", arrayOf(cutoff.toString()))
    }

    override fun messageCount(): Int =
        dbHelper.readableDatabase.rawQuery("SELECT COUNT(*) FROM $MESSAGES", null).use {
            if (it.moveToFirst()) it.getInt(0) else 0
        }

    private fun countMessages(phoneId: String): Int =
        dbHelper.readableDatabase.rawQuery(
            "SELECT COUNT(*) FROM $MESSAGES WHERE $PHONE_ID = ?",
            arrayOf(phoneId),
        ).use { if (it.moveToFirst()) it.getInt(0) else 0 }

    // ---------------------------------------------------------------- settings

    override fun settings(): Settings = SettingsCodec.decode(prefs.all)

    override fun saveSettings(settings: Settings) {
        val editor = prefs.edit()
        for ((key, value) in SettingsCodec.encode(settings)) {
            when (value) {
                is String -> editor.putString(key, value)
                is Int -> editor.putInt(key, value)
                is Boolean -> editor.putBoolean(key, value)
            }
        }
        editor.apply()
    }

    // ------------------------------------------------------------------ mapping

    private fun readPhone(cursor: Cursor): PhoneDevice = PhoneDevice(
        id = cursor.getString(cursor.getColumnIndexOrThrow(ID)),
        name = cursor.getString(cursor.getColumnIndexOrThrow(NAME)),
        url = cursor.getString(cursor.getColumnIndexOrThrow(URL)),
        clientId = cursor.getString(cursor.getColumnIndexOrThrow(CLIENT_ID)),
        fingerprint = cursor.getString(cursor.getColumnIndexOrThrow(FINGERPRINT)),
        lastSmsId = cursor.getLong(cursor.getColumnIndexOrThrow(LAST_SMS_ID)),
        lastSyncAt = cursor.getLong(cursor.getColumnIndexOrThrow(LAST_SYNC_AT)),
        lastError = cursor.getString(cursor.getColumnIndexOrThrow(LAST_ERROR)),
        authError = cursor.getInt(cursor.getColumnIndexOrThrow(AUTH_ERROR)) != 0,
        createdAt = cursor.getLong(cursor.getColumnIndexOrThrow(CREATED_AT)),
        health = HealthJson.decode(cursor.getStringOrNull(cursor.getColumnIndexOrThrow(HEALTH_JSON))),
    )

    private fun phoneValues(phone: PhoneDevice): ContentValues = ContentValues().apply {
        put(ID, phone.id)
        put(NAME, phone.name)
        put(URL, phone.url)
        put(CLIENT_ID, phone.clientId)
        put(FINGERPRINT, phone.fingerprint)
        put(LAST_SMS_ID, phone.lastSmsId)
        put(LAST_SYNC_AT, phone.lastSyncAt)
        put(LAST_ERROR, phone.lastError)
        put(AUTH_ERROR, if (phone.authError) 1 else 0)
        put(CREATED_AT, phone.createdAt)
        if (phone.health == null) putNull(HEALTH_JSON) else put(HEALTH_JSON, HealthJson.encode(phone.health))
    }

    private fun messageValues(phoneId: String, row: SmsMessage, seen: Boolean): ContentValues =
        messageContentValues(row).apply {
            put(PHONE_ID, phoneId)
            put(SEEN, if (seen) 1 else 0)
        }

    private fun messageContentValues(row: SmsMessage): ContentValues = ContentValues().apply {
        put(ID, row.id)
        put(ADDRESS, row.address)
        put(BODY, row.body)
        put(DATE, row.date)
        put(TYPE, row.type)
        put(SLOT, row.slot)
        put(SUB_ID, row.subId)
        put(CARRIER, row.carrier)
        put(SIM_NUMBER, row.simNumber)
        put(READ, if (row.read) 1 else 0)
    }

    private fun readMessages(cursor: Cursor): List<SmsMessage> = buildList {
        while (cursor.moveToNext()) {
            add(
                SmsMessage(
                    phoneId = cursor.getString(cursor.getColumnIndexOrThrow(PHONE_ID)),
                    id = cursor.getLong(cursor.getColumnIndexOrThrow(ID)),
                    address = cursor.getString(cursor.getColumnIndexOrThrow(ADDRESS)),
                    body = cursor.getString(cursor.getColumnIndexOrThrow(BODY)),
                    date = cursor.getLong(cursor.getColumnIndexOrThrow(DATE)),
                    type = cursor.getString(cursor.getColumnIndexOrThrow(TYPE)),
                    slot = cursor.getInt(cursor.getColumnIndexOrThrow(SLOT)),
                    subId = cursor.getInt(cursor.getColumnIndexOrThrow(SUB_ID)),
                    carrier = cursor.getString(cursor.getColumnIndexOrThrow(CARRIER)),
                    simNumber = cursor.getString(cursor.getColumnIndexOrThrow(SIM_NUMBER)),
                    read = cursor.getInt(cursor.getColumnIndexOrThrow(READ)) != 0,
                    seen = cursor.getInt(cursor.getColumnIndexOrThrow(SEEN)) != 0,
                ),
            )
        }
    }

    private fun cachedContent(db: SQLiteDatabase, phoneId: String, id: Long): CachedContent? =
        db.query(
            MESSAGES,
            arrayOf(ADDRESS, BODY, DATE, TYPE, SLOT, SUB_ID, CARRIER, SIM_NUMBER, READ),
            "$PHONE_ID = ? AND $ID = ?",
            arrayOf(phoneId, id.toString()),
            null,
            null,
            null,
        ).use { cursor ->
            if (!cursor.moveToFirst()) return@use null
            CachedContent(
                address = cursor.getString(0),
                body = cursor.getString(1),
                date = cursor.getLong(2),
                type = cursor.getString(3),
                slot = cursor.getInt(4),
                subId = cursor.getInt(5),
                carrier = cursor.getString(6),
                simNumber = cursor.getString(7),
                read = cursor.getInt(8) != 0,
            )
        }

    private fun Cursor.getStringOrNull(index: Int): String? =
        if (isNull(index)) null else getString(index)

    /** Content columns compared to decide `added` vs `updated` (never `seen`). */
    private data class CachedContent(
        val address: String,
        val body: String,
        val date: Long,
        val type: String,
        val slot: Int,
        val subId: Int,
        val carrier: String,
        val simNumber: String,
        val read: Boolean,
    ) {
        companion object {
            fun of(row: SmsMessage) = CachedContent(
                address = row.address,
                body = row.body,
                date = row.date,
                type = row.type,
                slot = row.slot,
                subId = row.subId,
                carrier = row.carrier,
                simNumber = row.simNumber,
                read = row.read,
            )
        }
    }

    private class Helper(context: Context) : SQLiteOpenHelper(context, DB_NAME, null, DB_VERSION) {
        override fun onCreate(db: SQLiteDatabase) {
            db.execSQL(
                """
                CREATE TABLE $PHONES (
                    $ID TEXT PRIMARY KEY NOT NULL,
                    $NAME TEXT NOT NULL DEFAULT '',
                    $URL TEXT NOT NULL DEFAULT '',
                    $CLIENT_ID TEXT NOT NULL DEFAULT '',
                    $TOKEN_ENC TEXT,
                    $FINGERPRINT TEXT NOT NULL DEFAULT '',
                    $LAST_SMS_ID INTEGER NOT NULL DEFAULT 0,
                    $LAST_SYNC_AT INTEGER NOT NULL DEFAULT 0,
                    $LAST_ERROR TEXT NOT NULL DEFAULT '',
                    $AUTH_ERROR INTEGER NOT NULL DEFAULT 0,
                    $CREATED_AT INTEGER NOT NULL DEFAULT 0,
                    $HEALTH_JSON TEXT
                )
                """.trimIndent(),
            )
            db.execSQL(
                """
                CREATE TABLE $MESSAGES (
                    $PHONE_ID TEXT NOT NULL,
                    $ID INTEGER NOT NULL,
                    $ADDRESS TEXT NOT NULL DEFAULT '',
                    $BODY TEXT NOT NULL DEFAULT '',
                    $DATE INTEGER NOT NULL DEFAULT 0,
                    $TYPE TEXT NOT NULL DEFAULT 'inbox',
                    $SLOT INTEGER NOT NULL DEFAULT -1,
                    $SUB_ID INTEGER NOT NULL DEFAULT 0,
                    $CARRIER TEXT NOT NULL DEFAULT '',
                    $SIM_NUMBER TEXT NOT NULL DEFAULT '',
                    $READ INTEGER NOT NULL DEFAULT 0,
                    $SEEN INTEGER NOT NULL DEFAULT 0,
                    PRIMARY KEY ($PHONE_ID, $ID)
                )
                """.trimIndent(),
            )
            db.execSQL("CREATE INDEX ${MESSAGES}_${DATE}_idx ON $MESSAGES ($DATE)")
        }

        override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) = Unit
    }

    private companion object {
        const val DB_NAME = "smsbridge-client.db"
        const val DB_VERSION = 1
        const val PREFS_NAME = "settings"
        const val DAY_MS = 86_400_000L

        const val PHONES = "phones"
        const val MESSAGES = "messages"

        const val ID = "id"
        const val NAME = "name"
        const val URL = "url"
        const val CLIENT_ID = "client_id"
        const val TOKEN_ENC = "token_enc"
        const val FINGERPRINT = "fingerprint"
        const val LAST_SMS_ID = "last_sms_id"
        const val LAST_SYNC_AT = "last_sync_at"
        const val LAST_ERROR = "last_error"
        const val AUTH_ERROR = "auth_error"
        const val CREATED_AT = "created_at"
        const val HEALTH_JSON = "health_json"

        const val PHONE_ID = "phone_id"
        const val ADDRESS = "address"
        const val BODY = "body"
        const val DATE = "date"
        const val TYPE = "type"
        const val SLOT = "slot"
        const val SUB_ID = "sub_id"
        const val CARRIER = "carrier"
        const val SIM_NUMBER = "sim_number"
        const val READ = "read"
        const val SEEN = "seen"
    }
}
