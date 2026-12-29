package tinydroid;

import android.os.Binder;
import android.security.keymaster.KeymasterArguments;
import java.security.*;
import java.security.spec.*;
import java.util.Date;
import javax.crypto.AEADBadTagException;
import javax.crypto.BadPaddingException;
import javax.crypto.Cipher;
import javax.crypto.IllegalBlockSizeException;
import javax.crypto.Mac;
import javax.crypto.spec.*;
import static android.security.keymaster.KeymasterDefs.*;

/** Conscrypt operations shared by the two Android Keystore service interfaces. */
final class KeyOps {
    private static final int OK = 1;
    private static final String SSL = "AndroidOpenSSL";
    /** `may`: what the key is and what it may be used for, null for things that are only kept here. */
    static final class Key {
        String name; KeymasterArguments may; byte[] raw, pub; Object secret, open;
        int alg() { return may.getEnum(KM_TAG_ALGORITHM, 0); }
        boolean may(int tag, int v) { return may.getEnums(tag).contains(v); }
        PrivateKey secret() throws GeneralSecurityException { if (secret == null) secret = KeyFactory.getInstance(alg() == KM_ALGORITHM_RSA ? "RSA" : "EC", SSL).generatePrivate(new PKCS8EncodedKeySpec(raw)); return (PrivateKey) secret; }
        PublicKey open() throws GeneralSecurityException { if (open == null) open = KeyFactory.getInstance(alg() == KM_ALGORITHM_RSA ? "RSA" : "EC", SSL).generatePublic(new X509EncodedKeySpec(pub)); return (PublicKey) open; }
    }
    static byte[] random(int n) { byte[] b = new byte[n]; new SecureRandom().nextBytes(b); return b; }
    static final class Op extends Binder { Cipher c; Signature s; Mac m; int bits; boolean check, dead; }
    static int wrong(String what, Exception e) { android.util.Log.w("tinydroid", "keystore, " + what + ": " + e); return KM_ERROR_UNKNOWN_ERROR; }
    /** A key may have several of these, a use of it has one. */
    static int one(KeymasterArguments a, int tag, int or) { java.util.List<Integer> l = a.getEnums(tag); return l.isEmpty() ? or : l.get(0); }
    static String digest(int d) { switch (d) { case KM_DIGEST_MD5: return "MD5"; case KM_DIGEST_SHA1: return "SHA1"; case KM_DIGEST_SHA_2_224: return "SHA224"; case KM_DIGEST_SHA_2_256: return "SHA256"; case KM_DIGEST_SHA_2_384: return "SHA384"; case KM_DIGEST_SHA_2_512: return "SHA512"; default: return "NONE"; } }

    static int start(Op o, Key k, int purpose, KeymasterArguments a, KeymasterArguments out) throws GeneralSecurityException {
        int alg = k.alg(), digest = one(a, KM_TAG_DIGEST, KM_DIGEST_NONE), pad = one(a, KM_TAG_PADDING, KM_PAD_NONE);
        boolean enc = purpose == KM_PURPOSE_ENCRYPT, sign = purpose == KM_PURPOSE_SIGN, pair = alg == KM_ALGORITHM_RSA || alg == KM_ALGORITHM_EC;
        // what is public needs no leave
        if (!pair || purpose == KM_PURPOSE_SIGN || purpose == KM_PURPOSE_DECRYPT) {
            if (!k.may(KM_TAG_PURPOSE, purpose)) return KM_ERROR_INCOMPATIBLE_PURPOSE;
            Date now = new Date(), d = k.may.getDate(KM_TAG_ACTIVE_DATETIME, null);
            if (d != null && now.before(d)) return KM_ERROR_KEY_NOT_YET_VALID;
            d = k.may.getDate(enc || sign ? KM_TAG_ORIGINATION_EXPIRE_DATETIME : KM_TAG_USAGE_EXPIRE_DATETIME, null);
            if (d != null && now.after(d)) return KM_ERROR_KEY_EXPIRED;
            if (alg != KM_ALGORITHM_AES && alg != KM_ALGORITHM_3DES && a.containsTag(KM_TAG_DIGEST) && !k.may(KM_TAG_DIGEST, digest)) return KM_ERROR_INCOMPATIBLE_DIGEST;
            if (alg != KM_ALGORITHM_EC && alg != KM_ALGORITHM_HMAC && !k.may(KM_TAG_PADDING, pad)) return KM_ERROR_INCOMPATIBLE_PADDING_MODE;
        }
        o.check = purpose == KM_PURPOSE_VERIFY;
        switch (alg) {
            case KM_ALGORITHM_AES: case KM_ALGORITHM_3DES: {
                int mode = one(a, KM_TAG_BLOCK_MODE, -1);
                if (!k.may(KM_TAG_BLOCK_MODE, mode)) return KM_ERROR_INCOMPATIBLE_BLOCK_MODE;
                byte[] iv = a.getBytes(KM_TAG_NONCE, null);
                int n = mode == KM_MODE_ECB ? 0 : mode == KM_MODE_GCM ? 12 : alg == KM_ALGORITHM_AES ? 16 : 8;
                if (n == 0) iv = null;
                else if (iv == null) { if (!enc) return KM_ERROR_MISSING_NONCE; iv = random(n); }
                else if (enc && !k.may.getBoolean(KM_TAG_CALLER_NONCE)) return KM_ERROR_CALLER_NONCE_PROHIBITED;
                else if (iv.length != n) return KM_ERROR_INVALID_NONCE;
                AlgorithmParameterSpec p = iv == null ? null : new IvParameterSpec(iv);
                if (mode == KM_MODE_GCM) {
                    int t = (int) a.getUnsignedInt(KM_TAG_MAC_LENGTH, -1);
                    if (t < 0) return KM_ERROR_MISSING_MAC_LENGTH;
                    if (t % 8 != 0 || t < 96 || t > 128) return KM_ERROR_UNSUPPORTED_MAC_LENGTH;
                    if (t < k.may.getUnsignedInt(KM_TAG_MIN_MAC_LENGTH, 0)) return KM_ERROR_INVALID_MAC_LENGTH;
                    p = new GCMParameterSpec(t, iv);
                }
                String t = alg == KM_ALGORITHM_AES ? "AES" : "DESede";
                o.c = Cipher.getInstance(t + "/" + (mode == KM_MODE_ECB ? "ECB" : mode == KM_MODE_CBC ? "CBC" : mode == KM_MODE_CTR ? "CTR" : "GCM") + (pad == KM_PAD_PKCS7 ? "/PKCS5Padding" : "/NoPadding"), SSL);
                o.c.init(enc ? Cipher.ENCRYPT_MODE : Cipher.DECRYPT_MODE, new SecretKeySpec(k.raw, t), p);
                if (enc && iv != null) out.addBytes(KM_TAG_NONCE, iv);
                return OK;
            }
            case KM_ALGORITHM_HMAC: {
                String t = "Hmac" + digest(digest);
                o.m = Mac.getInstance(t, SSL);
                o.m.init(new SecretKeySpec(k.raw, t));
                o.bits = (int) a.getUnsignedInt(KM_TAG_MAC_LENGTH, o.m.getMacLength() * 8);
                if (o.bits % 8 != 0 || o.bits > o.m.getMacLength() * 8) return KM_ERROR_UNSUPPORTED_MAC_LENGTH;
                return o.bits < k.may.getUnsignedInt(KM_TAG_MIN_MAC_LENGTH, 0) ? KM_ERROR_INVALID_MAC_LENGTH : OK;
            }
            case KM_ALGORITHM_EC: o.s = Signature.getInstance(digest(digest) + "withECDSA", SSL); break;
            case KM_ALGORITHM_RSA:
                if (sign || o.check) {
                    if (pad == KM_PAD_RSA_PSS && digest != KM_DIGEST_NONE) o.s = Signature.getInstance(digest(digest) + "withRSA/PSS", SSL);
                    else if (pad == KM_PAD_RSA_PKCS1_1_5_SIGN) o.s = Signature.getInstance(digest(digest) + "withRSA", SSL);
                    else return KM_ERROR_UNSUPPORTED_PADDING_MODE;
                    break;
                }
                String t = pad == KM_PAD_NONE ? "NoPadding" : pad == KM_PAD_RSA_PKCS1_1_5_ENCRYPT ? "PKCS1Padding" : pad == KM_PAD_RSA_OAEP ? "OAEPPadding" : null;
                if (t == null) return KM_ERROR_UNSUPPORTED_PADDING_MODE;
                o.c = Cipher.getInstance("RSA/ECB/" + t, SSL);
                AlgorithmParameterSpec p = pad == KM_PAD_RSA_OAEP ? new OAEPParameterSpec(digest == KM_DIGEST_SHA1 ? "SHA-1" : digest == KM_DIGEST_MD5 ? "MD5" : digest(digest).replace("SHA", "SHA-"), "MGF1", MGF1ParameterSpec.SHA1, PSource.PSpecified.DEFAULT) : null;
                if (enc) o.c.init(Cipher.ENCRYPT_MODE, k.open(), p); else o.c.init(Cipher.DECRYPT_MODE, k.secret(), p);
                return OK;
            default: return KM_ERROR_UNSUPPORTED_ALGORITHM;
        }
        if (o.check) o.s.initVerify(k.open()); else o.s.initSign(k.secret());
        return OK;
    }
    static byte[] feed(Op o, byte[] ad, byte[] in) throws GeneralSecurityException {
        byte[] r = null;
        if (ad != null && ad.length > 0 && o.c != null) o.c.updateAAD(ad);
        if (in != null && in.length > 0) if (o.c != null) r = o.c.update(in); else if (o.s != null) o.s.update(in); else o.m.update(in);
        return r == null ? new byte[0] : r;
    }
    /** What the framework makes its exceptions of. */
    static int why(GeneralSecurityException e) { return e instanceof AEADBadTagException ? KM_ERROR_VERIFICATION_FAILED : e instanceof BadPaddingException ? KM_ERROR_INVALID_ARGUMENT : e instanceof IllegalBlockSizeException ? KM_ERROR_INVALID_INPUT_LENGTH : wrong("operation", e); }
}
