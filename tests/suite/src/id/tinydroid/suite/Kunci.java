package id.tinydroid.suite;

import android.security.KeyPairGeneratorSpec;
import android.security.keystore.*;
import java.math.BigInteger;
import java.security.*;
import java.security.interfaces.*;
import java.security.spec.*;
import java.util.*;
import javax.crypto.*;
import javax.crypto.spec.*;

/** The keystore, used the ways apps use it. */
class Kunci {
    static void eq(Object a, Object b) { Suite.eq(a, b); }
    static final byte[] M = "pesan rahasia yang cukup panjang untuk beberapa blok".getBytes();
    static KeyStore store() throws Exception { KeyStore k = KeyStore.getInstance("AndroidKeyStore"); k.load(null); return k; }

    static void all(Suite s) {
        s.test("keystore: secret keys", () -> {
            List<String> names = new ArrayList<>(); for (Provider p : Security.getProviders()) names.add(p.getName());
            eq(names, Arrays.asList("AndroidNSSP", "AndroidOpenSSL", "CertPathProvider", "AndroidKeyStoreBCWorkaround", "BC", "HarmonyJSSE", "AndroidKeyStore"));
            KeyStore k = store();
            for (String a : Collections.list(k.aliases())) k.deleteEntry(a);
            eq(k.size(), 0); eq(k.containsAlias("aes"), false);
            KeyGenerator g = KeyGenerator.getInstance("AES", "AndroidKeyStore");
            g.init(new KeyGenParameterSpec.Builder("aes", KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT).setBlockModes("GCM").setEncryptionPaddings("NoPadding").setKeySize(256).build());
            SecretKey a = g.generateKey(); eq(a.getEncoded(), null);
            Cipher c = Cipher.getInstance("AES/GCM/NoPadding"); c.init(Cipher.ENCRYPT_MODE, a); byte[] iv = c.getIV(); eq(iv.length, 12); c.updateAAD("kepala".getBytes()); byte[] x = c.doFinal(M); eq(x.length, M.length + 16);
            // as after a restart: from the store and not the object that was made
            SecretKey b = (SecretKey) store().getKey("aes", null);
            c = Cipher.getInstance("AES/GCM/NoPadding"); c.init(Cipher.DECRYPT_MODE, b, new GCMParameterSpec(128, iv)); c.updateAAD("kepala".getBytes()); eq(new String(c.doFinal(x)), new String(M));
            x[3] ^= 1; c.init(Cipher.DECRYPT_MODE, b, new GCMParameterSpec(128, iv)); c.updateAAD("kepala".getBytes()); try { c.doFinal(x); eq(1, 2); } catch (AEADBadTagException e) { }
            try { c.init(Cipher.ENCRYPT_MODE, b, new GCMParameterSpec(128, iv)); eq(1, 2); } catch (InvalidAlgorithmParameterException e) { }
            try { Cipher.getInstance("AES/CBC/PKCS7Padding").init(Cipher.ENCRYPT_MODE, b); eq(1, 2); } catch (InvalidKeyException e) { }
            KeyInfo i = (KeyInfo) SecretKeyFactory.getInstance("AES", "AndroidKeyStore").getKeySpec(b, KeyInfo.class);
            eq(i.getKeySize(), 256); eq(i.isInsideSecureHardware(), false); eq(i.getOrigin(), KeyProperties.ORIGIN_GENERATED); eq(Arrays.toString(i.getBlockModes()), "[GCM]"); eq(i.isUserAuthenticationRequired(), false);
            g.init(new KeyGenParameterSpec.Builder("cbc", 3).setBlockModes("CBC", "CTR", "ECB").setEncryptionPaddings("PKCS7Padding", "NoPadding").setRandomizedEncryptionRequired(false).build()); a = g.generateKey();
            for (String t : new String[] { "AES/CBC/PKCS7Padding", "AES/CTR/NoPadding", "AES/ECB/PKCS7Padding" }) { c = Cipher.getInstance(t); c.init(1, a); iv = c.getIV(); x = c.doFinal(M); if (iv == null) c.init(2, a); else c.init(2, a, new IvParameterSpec(iv)); eq(new String(c.doFinal(x)), new String(M)); }
            // larger than what goes to the keystore at once
            byte[] big = new byte[200_000]; new Random(5).nextBytes(big); c = Cipher.getInstance("AES/CBC/PKCS7Padding"); c.init(1, a, new IvParameterSpec(new byte[16])); x = c.doFinal(big); c.init(2, a, new IvParameterSpec(new byte[16])); eq(Arrays.equals(c.doFinal(x), big), true);
            // a key somebody brings has to give what it gives elsewhere
            SecretKey own = new SecretKeySpec("0123456789abcdef".getBytes(), "AES"); k.setEntry("own", new KeyStore.SecretKeyEntry(own), new KeyProtection.Builder(3).setBlockModes("CBC").setEncryptionPaddings("PKCS7Padding").setRandomizedEncryptionRequired(false).build());
            c.init(1, k.getKey("own", null), new IvParameterSpec(new byte[16])); x = c.doFinal(M); Cipher d = Cipher.getInstance("AES/CBC/PKCS5Padding"); d.init(1, own, new IvParameterSpec(new byte[16])); eq(Suite.hex(x), Suite.hex(d.doFinal(M)));
            g = KeyGenerator.getInstance("HmacSHA256", "AndroidKeyStore"); g.init(new KeyGenParameterSpec.Builder("mac", KeyProperties.PURPOSE_SIGN).build()); g.generateKey();
            Mac m = Mac.getInstance("HmacSHA256"); m.init(k.getKey("mac", null)); x = m.doFinal(M); eq(x.length, 32); m.init(store().getKey("mac", null)); m.update(M, 0, 10); m.update(M, 10, M.length - 10); eq(Suite.hex(m.doFinal()), Suite.hex(x));
            List<String> l = Collections.list(k.aliases()); Collections.sort(l); eq(l, Arrays.asList("aes", "cbc", "mac", "own")); eq(k.isKeyEntry("aes"), true); eq(k.isCertificateEntry("aes"), false); eq(k.getCreationDate("aes") != null, true); eq(k.getEntry("aes", null) instanceof KeyStore.SecretKeyEntry, true);
            k.deleteEntry("aes"); eq(k.containsAlias("aes"), false); eq(k.getKey("aes", null), null);
            try { c = Cipher.getInstance("AES/GCM/NoPadding"); c.init(1, b); eq(1, 2); } catch (InvalidKeyException e) { }
            try { g = KeyGenerator.getInstance("AES", "AndroidKeyStore"); g.init(new KeyGenParameterSpec.Builder("auth", 3).setBlockModes("GCM").setEncryptionPaddings("NoPadding").setUserAuthenticationRequired(true).build()); eq(1, 2); } catch (InvalidAlgorithmParameterException e) { }
            for (String n : new String[] { "cbc", "mac", "own" }) k.deleteEntry(n);
        });
        s.test("keystore: replacing an alias invalidates previous handles", () -> {
            KeyStore k = store();
            KeyGenerator g = KeyGenerator.getInstance("AES", "AndroidKeyStore");
            g.init(new KeyGenParameterSpec.Builder("replace", 3).setBlockModes("GCM").setEncryptionPaddings("NoPadding").build());
            SecretKey old = g.generateKey();
            SecretKey current = g.generateKey();
            Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
            c.init(Cipher.ENCRYPT_MODE, current);
            eq(c.doFinal(M).length, M.length + 16);
            if (android.os.Build.VERSION.SDK_INT >= 31) {
                try { c.init(Cipher.ENCRYPT_MODE, old); eq(1, 2); } catch (InvalidKeyException expected) { }
            }
            k.deleteEntry("replace");
        });
        // Use the two phases in separate processes with the same test data folder.
        if (!Suite.prop("debug.key.phase").isEmpty()) s.test("key persistence", () -> {
            KeyStore k = store();
            Mac m = Mac.getInstance("HmacSHA256");
            android.content.SharedPreferences state = s.getSharedPreferences("test-key", 0);
            if (Suite.prop("debug.key.phase").equals("write")) {
                KeyGenerator g = KeyGenerator.getInstance("HmacSHA256", "AndroidKeyStore");
                g.init(new KeyGenParameterSpec.Builder("persistent", KeyProperties.PURPOSE_SIGN).build());
                m.init(g.generateKey());
                eq(state.edit().putString("expected", Suite.hex(m.doFinal(M))).commit(), true);
            } else {
                m.init(k.getKey("persistent", null));
                eq(Suite.hex(m.doFinal(M)), state.getString("expected", ""));
                k.deleteEntry("persistent");
                eq(state.edit().clear().commit(), true);
            }
        });
        if (android.os.Build.VERSION.SDK_INT >= 31) s.test("keystore: encryption only", () -> {
            KeyStore k = store();
            KeyPairGenerator g = KeyPairGenerator.getInstance("RSA", "AndroidKeyStore");
            g.initialize(new KeyGenParameterSpec.Builder("only", KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                    .setKeySize(2048).setEncryptionPaddings("OAEPPadding").setDigests("SHA-256", "SHA-1").build());
            KeyPair p = g.generateKeyPair();
            java.security.cert.Certificate cert = k.getCertificate("only");
            eq(cert.getPublicKey(), p.getPublic());
            try { cert.verify(p.getPublic()); eq(1, 2); } catch (GeneralSecurityException expected) { }
            PrivateKey privateKey = (PrivateKey) k.getKey("only", null);
            try {
                Signature sig = Signature.getInstance("SHA256withRSA");
                sig.initSign(privateKey); sig.update(M); sig.sign(); eq(1, 2);
            } catch (InvalidKeyException expected) { }
            Cipher c = Cipher.getInstance("RSA/ECB/OAEPWithSHA-256AndMGF1Padding");
            OAEPParameterSpec spec = new OAEPParameterSpec("SHA-256", "MGF1", MGF1ParameterSpec.SHA1, PSource.PSpecified.DEFAULT);
            c.init(Cipher.ENCRYPT_MODE, cert.getPublicKey(), spec);
            byte[] sealed = c.doFinal(M);
            c.init(Cipher.DECRYPT_MODE, privateKey, spec);
            eq(Arrays.equals(c.doFinal(sealed), M), true);
            k.deleteEntry("only");
        });
        s.test("keystore: key pairs", () -> {
            KeyStore k = store();
            KeyPairGenerator g = KeyPairGenerator.getInstance("EC", "AndroidKeyStore");
            KeyGenParameterSpec ecSpec = new KeyGenParameterSpec.Builder("ec", KeyProperties.PURPOSE_SIGN | KeyProperties.PURPOSE_VERIFY).setAlgorithmParameterSpec(new ECGenParameterSpec("secp256r1")).setDigests("SHA-256", "NONE").build();
            g.initialize(ecSpec);
            KeyPair p = g.generateKeyPair(); eq(p.getPrivate().getEncoded(), null); eq(((ECKey) p.getPrivate()).getParams().getCurve().getField().getFieldSize(), 256);
            PrivateKey q = (PrivateKey) store().getKey("ec", null); PublicKey o = store().getCertificate("ec").getPublicKey(); eq(o, p.getPublic());
            Signature s1 = Signature.getInstance("SHA256withECDSA"); s1.initSign(q); s1.update(M); byte[] x = s1.sign();
            PublicKey plain = KeyFactory.getInstance("EC").generatePublic(new X509EncodedKeySpec(o.getEncoded()));
            for (PublicKey v : new PublicKey[] { plain, p.getPublic() }) { s1 = Signature.getInstance("SHA256withECDSA"); s1.initVerify(v); s1.update(M); eq(s1.verify(x), true); s1.initVerify(v); s1.update(M, 1, 5); eq(s1.verify(x), false); }
            try { s1 = Signature.getInstance("SHA512withECDSA"); s1.initSign(q); s1.update(M); s1.sign(); eq(1, 2); } catch (InvalidKeyException e) { }
            store().getCertificate("ec").verify(o); eq(((java.security.cert.X509Certificate) k.getCertificate("ec")).getSubjectDN().getName(), ecSpec.getCertificateSubject().getName());
            try { g.initialize(new KeyGenParameterSpec.Builder("att", KeyProperties.PURPOSE_SIGN).setDigests("SHA-256").setAttestationChallenge(new byte[16]).build()); g.generateKeyPair(); eq(1, 2); } catch (ProviderException e) { } eq(k.containsAlias("att"), false);
            // brought from outside, with a certificate
            KeyStore.PrivateKeyEntry e0 = (KeyStore.PrivateKeyEntry) k.getEntry("ec", null); KeyPairGenerator h = KeyPairGenerator.getInstance("EC"); h.initialize(new ECGenParameterSpec("secp256r1")); KeyPair own = h.generateKeyPair();
            try { k.setEntry("own", new KeyStore.PrivateKeyEntry(e0.getPrivateKey(), new java.security.cert.Certificate[] { e0.getCertificate() }), new KeyProtection.Builder(KeyProperties.PURPOSE_SIGN).build()); } catch (KeyStoreException e) { }
            g = KeyPairGenerator.getInstance("RSA", "AndroidKeyStore");
            g.initialize(new KeyGenParameterSpec.Builder("rsa", 15).setKeySize(1024).setDigests("SHA-256", "SHA-1").setSignaturePaddings("PKCS1", "PSS").setEncryptionPaddings("PKCS1Padding", "OAEPPadding").setCertificateSubject(new javax.security.auth.x500.X500Principal("CN=uji")).setCertificateSerialNumber(BigInteger.TEN).build());
            p = g.generateKeyPair(); eq(((RSAPublicKey) p.getPublic()).getModulus().bitLength(), 1024);
            plain = KeyFactory.getInstance("RSA").generatePublic(new X509EncodedKeySpec(p.getPublic().getEncoded()));
            for (String t : new String[] { "SHA256withRSA", "SHA256withRSA/PSS" }) { s1 = Signature.getInstance(t); s1.initSign(p.getPrivate()); s1.update(M); x = s1.sign(); s1 = Signature.getInstance(t); s1.initVerify(plain); s1.update(M); eq(s1.verify(x), true); }
            for (String t : new String[] { "RSA/ECB/PKCS1Padding", "RSA/ECB/OAEPWithSHA-256AndMGF1Padding" }) {
                Cipher c = Cipher.getInstance(t); AlgorithmParameterSpec a = t.contains("OAEP") ? new OAEPParameterSpec("SHA-256", "MGF1", MGF1ParameterSpec.SHA1, PSource.PSpecified.DEFAULT) : null;
                c.init(Cipher.ENCRYPT_MODE, plain, a); x = c.doFinal("kunci sesi".getBytes()); c = Cipher.getInstance(t); c.init(Cipher.DECRYPT_MODE, k.getKey("rsa", null), a); eq(new String(c.doFinal(x)), "kunci sesi");
            }
            Cipher w = Cipher.getInstance("RSA/ECB/PKCS1Padding"); w.init(Cipher.WRAP_MODE, plain); SecretKey sk = new SecretKeySpec(new byte[16], "AES"); x = w.wrap(sk); w = Cipher.getInstance("RSA/ECB/PKCS1Padding"); w.init(Cipher.UNWRAP_MODE, k.getKey("rsa", null)); eq(Suite.hex(w.unwrap(x, "AES", Cipher.SECRET_KEY).getEncoded()), Suite.hex(sk.getEncoded()));
            eq(((java.security.cert.X509Certificate) k.getCertificate("rsa")).getSubjectDN().getName(), "CN=uji"); eq(((java.security.cert.X509Certificate) k.getCertificate("rsa")).getSerialNumber(), BigInteger.TEN); eq(k.getCertificateChain("rsa").length, 1); eq(k.getCertificateAlias(k.getCertificate("rsa")), "rsa");
            // the way before Android 6
            Calendar end = Calendar.getInstance(); end.add(Calendar.YEAR, 1);
            g.initialize(new KeyPairGeneratorSpec.Builder(s).setAlias("lama").setSubject(new javax.security.auth.x500.X500Principal("CN=lama")).setSerialNumber(BigInteger.ONE).setStartDate(new Date()).setEndDate(end.getTime()).setKeySize(1024).build()); p = g.generateKeyPair(); s1 = Signature.getInstance("SHA1withRSA"); s1.initSign(p.getPrivate()); s1.update(M); x = s1.sign(); s1.initVerify(p.getPublic()); s1.update(M); eq(s1.verify(x), true);
            for (String a : Collections.list(k.aliases())) k.deleteEntry(a); eq(k.size(), 0);
        });
    }
}
