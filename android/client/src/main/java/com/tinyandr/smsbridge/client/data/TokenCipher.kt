package com.tinyandr.smsbridge.client.data

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Android Keystore sealing for the pairing token — the equivalent of the Windows
 * client's DPAPI blob (`windows-rust/src/dpapi.rs`).
 *
 * AES-256-GCM with a fixed, non-exportable Keystore alias; the stored form is
 * `Base64(iv || ciphertext || tag)` (no wrap, so it survives a preferences copy
 * unchanged). Anything that cannot be decrypted (app data restored on another
 * device, key invalidated by a lock-screen change) becomes the empty string,
 * which makes the repository tell the user to pair again instead of crashing.
 */
class TokenCipher(private val alias: String = ALIAS) {

    /** Seals [token]; an empty token stays empty (nothing to protect). */
    fun seal(token: String): String {
        if (token.isEmpty()) return ""
        return try {
            val cipher = Cipher.getInstance(TRANSFORM)
            cipher.init(Cipher.ENCRYPT_MODE, secretKey())
            val sealed = cipher.doFinal(token.toByteArray(Charsets.UTF_8))
            val blob = ByteArray(cipher.iv.size + sealed.size)
            cipher.iv.copyInto(blob)
            sealed.copyInto(blob, cipher.iv.size)
            Base64.encodeToString(blob, Base64.NO_WRAP)
        } catch (_: Exception) {
            ""
        }
    }

    /** Opens [sealed]; `""` means the credential is unusable and must be re-paired. */
    fun open(sealed: String): String {
        if (sealed.isEmpty()) return ""
        return try {
            val blob = Base64.decode(sealed, Base64.NO_WRAP)
            if (blob.size <= IV_BYTES) return ""
            val cipher = Cipher.getInstance(TRANSFORM)
            cipher.init(
                Cipher.DECRYPT_MODE,
                secretKey(),
                GCMParameterSpec(TAG_BITS, blob, 0, IV_BYTES),
            )
            String(cipher.doFinal(blob, IV_BYTES, blob.size - IV_BYTES), Charsets.UTF_8)
        } catch (_: Exception) {
            ""
        }
    }

    private fun secretKey(): SecretKey {
        val keyStore = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        val existing = keyStore.getKey(alias, null) as? SecretKey
        if (existing != null) return existing
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(
                alias,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setRandomizedEncryptionRequired(true)
                .build(),
        )
        return generator.generateKey()
    }

    companion object {
        /** Fixed alias: changing it invalidates every stored token. */
        const val ALIAS = "smsbridge_client_token_v1"
        private const val ANDROID_KEYSTORE = "AndroidKeyStore"
        private const val TRANSFORM = "AES/GCM/NoPadding"
        private const val IV_BYTES = 12
        private const val TAG_BITS = 128
    }
}
