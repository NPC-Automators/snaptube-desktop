package com.snaptube.desktop.extractor.onesie

import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Wave K5c - port of the original `o.su7` crypto primitive
 * (EXTRACTOR-RE.md s8.3, audit-verified).
 *
 * Client key material is 32 bytes: AES key = `key[0..16]`, HMAC key =
 * `key[16..32]`.
 *
 * Encrypt (`su7.b`): fresh [SecureRandom] 16-byte IV,
 * `AES/CTR/NoPadding` encrypt, then `HmacSHA256` over
 * **ciphertext || IV** (encrypt-then-MAC) with the full 32-byte tag.
 *
 * Decrypt (`su7.a`): AES-CTR decrypt with `key[0..16]` + the given IV,
 * then verify `HmacSHA256` over **ciphertext || IV** with `key[16..32]`
 * using [MessageDigest.isEqual]. The original's decrypt-then-verify
 * order is preserved; the plaintext is discarded on mismatch by the
 * throw.
 */
object Su7Crypto {

    /** The `{a, b, c}` triple of the original `su7.b`, named. */
    class EncryptedPayload(
        val ciphertext: ByteArray,
        val hmac: ByteArray,
        val iv: ByteArray
    ) {
        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is EncryptedPayload) return false
            return ciphertext.contentEquals(other.ciphertext) &&
                hmac.contentEquals(other.hmac) &&
                iv.contentEquals(other.iv)
        }

        override fun hashCode(): Int {
            var result = ciphertext.contentHashCode()
            result = 31 * result + hmac.contentHashCode()
            result = 31 * result + iv.contentHashCode()
            return result
        }
    }

    private const val KEY_LENGTH = 32
    private const val HALF_KEY_LENGTH = 16
    private const val IV_LENGTH = 16

    /** Original: `su7.b(clientKey, plaintext)`. */
    fun encrypt(clientKey: ByteArray, plaintext: ByteArray): EncryptedPayload {
        if (clientKey.size != KEY_LENGTH) {
            throw IllegalArgumentException("Invalid client key length")
        }
        val iv = ByteArray(IV_LENGTH).also { SecureRandom().nextBytes(it) }
        val ciphertext = aesCtr(clientKey.copyOfRange(0, HALF_KEY_LENGTH), iv, plaintext)
        val hmac = hmacSha256(clientKey.copyOfRange(HALF_KEY_LENGTH, KEY_LENGTH), ciphertext, iv)
        return EncryptedPayload(ciphertext = ciphertext, hmac = hmac, iv = iv)
    }

    /** Original: `su7.a(iv, hmac, ciphertext, clientKeyData)`. */
    fun decrypt(iv: ByteArray, hmac: ByteArray, ciphertext: ByteArray, clientKeyData: ByteArray): ByteArray {
        if (clientKeyData.size < KEY_LENGTH) {
            throw IllegalArgumentException("Invalid client key length")
        }
        val plaintext = aesCtr(clientKeyData.copyOfRange(0, HALF_KEY_LENGTH), iv, ciphertext)
        val expected = hmacSha256(clientKeyData.copyOfRange(HALF_KEY_LENGTH, KEY_LENGTH), ciphertext, iv)
        if (!MessageDigest.isEqual(expected, hmac)) {
            throw SecurityException("HMAC verification failed")
        }
        return plaintext
    }

    private fun aesCtr(aesKey: ByteArray, iv: ByteArray, input: ByteArray): ByteArray {
        val cipher = Cipher.getInstance("AES/CTR/NoPadding")
        cipher.init(
            Cipher.ENCRYPT_MODE,
            SecretKeySpec(aesKey, "AES"),
            IvParameterSpec(iv)
        )
        // CTR is symmetric: ENCRYPT_MODE serves both directions, as in
        // the original (decrypt path reuses the same transform).
        return cipher.doFinal(input)
    }

    private fun hmacSha256(hmacKey: ByteArray, ciphertext: ByteArray, iv: ByteArray): ByteArray {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(hmacKey, "HmacSHA256"))
        mac.update(ciphertext)
        return mac.doFinal(iv)
    }
}
