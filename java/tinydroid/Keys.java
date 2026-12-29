package tinydroid;

import static tinydroid.KeyOps.*;
import tinydroid.KeyOps.Key;

import android.os.*;
import android.security.KeyStore;
import android.security.keymaster.*;
import android.security.keystore.*;
import java.io.File;
import java.security.*;
import java.security.interfaces.RSAPrivateCrtKey;
import java.security.spec.*;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Date;
import javax.crypto.AEADBadTagException;
import javax.crypto.BadPaddingException;
import javax.crypto.Cipher;
import javax.crypto.IllegalBlockSizeException;
import javax.crypto.Mac;
import javax.crypto.spec.*;
import static android.security.keymaster.KeymasterDefs.*;

/**
 * The keystore daemon and the chip behind it. Keys are small files that belong to the app, Conscrypt does the
 * arithmetic. Everything apps see of it (the provider AndroidKeyStore, its key specs, KeyInfo, the exceptions)
 * is the framework's own code, which talks to this as it does to the daemon. There is no secure hardware, and
 * the keys say so; nothing vouches for them either, so attestation is refused as on a phone without it.
 */
public abstract class Keys extends IKeystoreService.Stub {
    private static final int OK = KeyStore.NO_ERROR, NONE = KeyStore.KEY_NOT_FOUND;
    private static final String SSL = "AndroidOpenSSL";
    private static boolean ordered;
    /** Called by the runtime before the list of security providers is made: with the two of the keystore, where a phone has them. */
    static Object providers() throws Exception {
        if (!ordered) {
            ordered = true;
            int n = 1;
            ArrayList<String> l = new ArrayList<>();
            for (String p; (p = Security.getProperty("security.provider." + n)) != null; n++) {
                if (p.endsWith(".BouncyCastleProvider")) l.add("android.security.keystore.AndroidKeyStoreBCWorkaroundProvider");
                l.add(p);
            }
            l.add("android.security.keystore.AndroidKeyStoreProvider");
            for (int i = 0; i < l.size(); i++) Security.setProperty("security.provider." + (i + 1), l.get(i));
        }
        java.lang.reflect.Method m = sun.security.jca.ProviderList.class.getDeclaredMethod("fromSecurityProperties");
        m.setAccessible(true);
        return Safe.first(m.invoke(null));
    }

    // ---- what is kept ----
    /** The key that was used last: most apps have one. */
    private Key last;
    private static File dir() { return new File("/data/user_de/0/" + Pm.get().app.packageName, "keystore"); }
    /** Names are the app's business and may hold anything, so files are called by a digest of them. */
    private static File file(String name) {
        try {
            StringBuilder s = new StringBuilder();
            for (byte b : MessageDigest.getInstance("SHA-256", SSL).digest(name.getBytes("UTF-8"))) if (s.length() < 40) s.append(Character.forDigit(b >> 4 & 15, 16)).append(Character.forDigit(b & 15, 16));
            return new File(dir(), s.toString());
        } catch (Exception e) { throw new IllegalStateException(e); }
    }
    private static Key read(File f) {
        Parcel p = Parcel.obtain();
        try {
            byte[] b = java.nio.file.Files.readAllBytes(f.toPath());
            p.unmarshall(b, 0, b.length); p.setDataPosition(0);
            if (p.readInt() != 1) return null;
            Key k = new Key();
            k.name = p.readString(); k.raw = p.createByteArray(); k.pub = p.createByteArray();
            if (p.readInt() != 0) k.may = KeymasterArguments.CREATOR.createFromParcel(p);
            return k;
        } catch (java.io.IOException e) { return null; } finally { p.recycle(); }
    }
    private synchronized Key find(String name) { if (last != null && last.name.equals(name)) return last; Key k = read(file(name)); if (k != null && k.may != null) last = k; return k; }
    private synchronized void keep(Key k) {
        Parcel p = Parcel.obtain();
        p.writeInt(1); p.writeString(k.name); p.writeByteArray(k.raw); p.writeByteArray(k.pub); p.writeInt(k.may != null ? 1 : 0);
        if (k.may != null) { k.may.writeToParcel(p, 0); last = k; }
        // whole or not at all: a key that is lost takes what it has locked with it
        File f = file(k.name), t = new File(f.getPath() + ".new");
        Apps.write(t, p.marshall());
        p.recycle();
        if (!t.renameTo(f)) android.util.Log.w("tinydroid", "key not kept: " + f);
    }
    private static KeymasterArguments copy(KeymasterArguments a) { Parcel p = Parcel.obtain(); a.writeToParcel(p, 0); p.setDataPosition(0); a = KeymasterArguments.CREATOR.createFromParcel(p); p.recycle(); return a; }
    /** The one number for which KeymasterArguments has no getter. */
    private static java.math.BigInteger exponent(KeymasterArguments a) {
        if (a.containsTag(KM_TAG_RSA_PUBLIC_EXPONENT)) try {
            java.lang.reflect.Method m = KeymasterArguments.class.getDeclaredMethod("getArgumentByTag", int.class);
            m.setAccessible(true);
            Object v = m.invoke(a, KM_TAG_RSA_PUBLIC_EXPONENT);
            m = KeymasterArguments.class.getDeclaredMethod("getLongTagValue", m.getReturnType());
            m.setAccessible(true);
            return (java.math.BigInteger) m.invoke(a, v);
        } catch (ReflectiveOperationException e) { }
        return RSAKeyGenParameterSpec.F4;
    }
    private static KeystoreResponse said(int code) { Parcel p = Parcel.obtain(); p.writeInt(code); p.writeString(""); p.setDataPosition(0); KeystoreResponse r = KeystoreResponse.CREATOR.createFromParcel(p); p.recycle(); return r; }
    /** Without secure hardware all of it is enforced by software. */
    private static KeyCharacteristics traits(Key k) { KeyCharacteristics c = new KeyCharacteristics(); c.hwEnforced = new KeymasterArguments(); c.swEnforced = copy(k.may); return c; }

    public int getState(int user) { return KeyStore.UNINITIALIZED; } // no lock screen
    public byte[] get(String name, int uid) { Key k = find(name); return k == null || k.may != null ? null : k.raw; }
    public int insert(String name, byte[] v, int uid, int flags) { Key k = new Key(); k.name = name; k.raw = v; keep(k); return OK; }
    public synchronized int del(String name, int uid) { if (last != null && last.name.equals(name)) last = null; return file(name).delete() ? OK : NONE; }
    public int exist(String name, int uid) { return file(name).exists() ? OK : NONE; }
    public String[] list(String prefix, int uid) {
        ArrayList<String> l = new ArrayList<>();
        File[] f = dir().listFiles();
        if (f != null) for (File x : f) { if (x.getName().endsWith(".new")) continue; Key k = read(x); if (k != null && k.name.startsWith(prefix)) l.add(k.name.substring(prefix.length())); }
        return l.toArray(new String[0]);
    }
    public long getmtime(String name, int uid) { File f = file(name); return f.exists() ? f.lastModified() : -1; }
    public int clear_uid(long uid) { last = null; Apps.rm(dir()); return OK; }
    public int isEmpty(int user) { String[] l = dir().list(); return l == null || l.length == 0 ? 1 : 0; }
    public int is_hardware_backed(String alg) { return 0; }
    public int addRngEntropy(IKeystoreResponseCallback cb, byte[] d, int flags) throws RemoteException { cb.onFinished(said(OK)); return OK; }

    // ---- keys ----
    public int generateKey(IKeystoreKeyCharacteristicsCallback cb, String name, KeymasterArguments a, byte[] entropy, int uid, int flags) throws RemoteException {
        if ((flags & KeyStore.FLAG_STRONGBOX) != 0) return KeyStore.HARDWARE_TYPE_UNAVAILABLE;
        Key k = new Key();
        k.name = name; k.may = copy(a);
        int n = (int) a.getUnsignedInt(KM_TAG_KEY_SIZE, -1);
        try {
            switch (k.alg()) {
                case KM_ALGORITHM_AES: if (n != 128 && n != 192 && n != 256) return KM_ERROR_UNSUPPORTED_KEY_SIZE; k.raw = random(n / 8); break;
                case KM_ALGORITHM_3DES: if (n != 168) return KM_ERROR_UNSUPPORTED_KEY_SIZE; k.raw = random(24); break;
                case KM_ALGORITHM_HMAC: if (n < 64 || n > 1024 || n % 8 != 0) return KM_ERROR_UNSUPPORTED_KEY_SIZE; k.raw = random(n / 8); break;
                case KM_ALGORITHM_RSA: case KM_ALGORITHM_EC: {
                    boolean rsa = k.alg() == KM_ALGORITHM_RSA;
                    KeyPairGenerator g = KeyPairGenerator.getInstance(rsa ? "RSA" : "EC", SSL);
                    if (rsa) g.initialize(new RSAKeyGenParameterSpec(n, exponent(a)));
                    else { if (n != 224 && n != 256 && n != 384 && n != 521) return KM_ERROR_UNSUPPORTED_KEY_SIZE; g.initialize(new ECGenParameterSpec(n == 256 ? "prime256v1" : "secp" + n + "r1")); }
                    KeyPair p = g.generateKeyPair();
                    k.raw = p.getPrivate().getEncoded(); k.pub = p.getPublic().getEncoded(); k.secret = p.getPrivate(); k.open = p.getPublic();
                    break;
                }
                default: return KM_ERROR_UNSUPPORTED_ALGORITHM;
            }
        } catch (GeneralSecurityException e) { return wrong("generate", e); }
        return made(cb, k, KM_ORIGIN_GENERATED);
    }
    private int made(IKeystoreKeyCharacteristicsCallback cb, Key k, int from) throws RemoteException {
        k.may.addEnum(KM_TAG_ORIGIN, from);
        k.may.addDate(KM_TAG_CREATION_DATETIME, new Date());
        keep(k);
        cb.onFinished(said(OK), traits(k));
        return OK;
    }
    public int importKey(IKeystoreKeyCharacteristicsCallback cb, String name, KeymasterArguments a, int format, byte[] data, int uid, int flags) throws RemoteException {
        if ((flags & KeyStore.FLAG_STRONGBOX) != 0) return KeyStore.HARDWARE_TYPE_UNAVAILABLE;
        Key k = new Key();
        k.name = name; k.may = copy(a); k.raw = data;
        int alg = k.alg(), n = data.length * 8;
        try {
            if (alg == KM_ALGORITHM_RSA || alg == KM_ALGORITHM_EC) {
                if (format != KM_KEY_FORMAT_PKCS8) return KM_ERROR_UNSUPPORTED_KEY_FORMAT;
                PrivateKey p = k.secret();
                // the other half is in there, too, and Conscrypt knows how to get it out
                Class<?> h = Class.forName("com.android.org.conscrypt.OpenSSLKeyHolder");
                java.lang.reflect.Method m = h.getDeclaredMethod("getOpenSSLKey"), q = m.getReturnType().getDeclaredMethod("getPublicKey");
                m.setAccessible(true); q.setAccessible(true);
                PublicKey o = (PublicKey) q.invoke(m.invoke(p));
                k.pub = o.getEncoded();
                if (o instanceof java.security.interfaces.RSAPublicKey) { java.security.interfaces.RSAPublicKey r = (java.security.interfaces.RSAPublicKey) o; n = r.getModulus().bitLength(); if (!k.may.containsTag(KM_TAG_RSA_PUBLIC_EXPONENT)) k.may.addUnsignedLong(KM_TAG_RSA_PUBLIC_EXPONENT, r.getPublicExponent()); }
                else n = ((java.security.interfaces.ECPublicKey) o).getParams().getCurve().getField().getFieldSize();
            } else {
                if (format != KM_KEY_FORMAT_RAW) return KM_ERROR_UNSUPPORTED_KEY_FORMAT;
                if (alg == KM_ALGORITHM_3DES && n == 192) n = 168;
                else if (alg == KM_ALGORITHM_AES ? n != 128 && n != 192 && n != 256 : alg != KM_ALGORITHM_HMAC || n == 0) return KM_ERROR_UNSUPPORTED_KEY_SIZE;
            }
        } catch (InvalidKeySpecException e) { return KM_ERROR_INVALID_ARGUMENT; } catch (GeneralSecurityException | ReflectiveOperationException e) { return wrong("import", e); }
        if (a.getUnsignedInt(KM_TAG_KEY_SIZE, n) != n) return KM_ERROR_IMPORT_PARAMETER_MISMATCH;
        if (!a.containsTag(KM_TAG_KEY_SIZE)) k.may.addUnsignedInt(KM_TAG_KEY_SIZE, n);
        return made(cb, k, KM_ORIGIN_IMPORTED);
    }
    public int getKeyCharacteristics(IKeystoreKeyCharacteristicsCallback cb, String name, KeymasterBlob client, KeymasterBlob app, int uid) throws RemoteException {
        Key k = find(name);
        if (k == null || k.may == null) return NONE;
        cb.onFinished(said(OK), traits(k));
        return OK;
    }
    public int exportKey(IKeystoreExportKeyCallback cb, String name, int format, KeymasterBlob client, KeymasterBlob app, int uid) throws RemoteException {
        Key k = find(name);
        int r = k == null || k.may == null ? NONE : k.pub == null || format != KM_KEY_FORMAT_X509 ? KM_ERROR_UNSUPPORTED_KEY_FORMAT : OK;
        Parcel p = Parcel.obtain();
        p.writeInt(r); p.writeByteArray(r == OK ? k.pub : null); p.setDataPosition(0);
        ExportResult x = ExportResult.CREATOR.createFromParcel(p);
        p.recycle();
        cb.onFinished(x);
        return OK;
    }
    public int attestKey(IKeystoreCertificateChainCallback cb, String name, KeymasterArguments a) { return KM_ERROR_UNIMPLEMENTED; }
    public int attestDeviceIds(IKeystoreCertificateChainCallback cb, KeymasterArguments a) { return KM_ERROR_CANNOT_ATTEST_IDS; }
    public int importWrappedKey(IKeystoreKeyCharacteristicsCallback cb, String name, byte[] key, String by, byte[] mask, KeymasterArguments a, long root, long finger) { return KeyStore.HARDWARE_TYPE_UNAVAILABLE; }

    // ---- using them ----
    public int begin(IKeystoreOperationResultCallback cb, IBinder app, String name, int purpose, boolean prune, KeymasterArguments a, byte[] entropy, int uid) throws RemoteException {
        Key k = find(name);
        if (k == null || k.may == null) return NONE;
        Op o = new Op();
        KeymasterArguments out = new KeymasterArguments();
        int r;
        try { r = start(o, k, purpose, a, out); } catch (InvalidKeyException | InvalidAlgorithmParameterException e) { wrong("begin", e); r = KM_ERROR_INVALID_ARGUMENT; } catch (GeneralSecurityException e) { r = wrong("begin", e); }
        if (r != OK) return r;
        cb.onFinished(new OperationResult(OK, o, System.identityHashCode(o), 0, new byte[0], out));
        return OK;
    }
    public int update(IKeystoreOperationResultCallback cb, IBinder t, KeymasterArguments a, byte[] in) throws RemoteException {
        if (!(t instanceof Op) || ((Op) t).dead) return KM_ERROR_INVALID_OPERATION_HANDLE;
        byte[] r;
        try { r = feed((Op) t, a == null ? null : a.getBytes(KM_TAG_ASSOCIATED_DATA, null), in); } catch (GeneralSecurityException e) { ((Op) t).dead = true; return why(e); }
        cb.onFinished(new OperationResult(OK, t, System.identityHashCode(t), in == null ? 0 : in.length, r, new KeymasterArguments()));
        return OK;
    }
    public int finish(IKeystoreOperationResultCallback cb, IBinder t, KeymasterArguments a, byte[] in, byte[] sig, byte[] entropy) throws RemoteException {
        if (!(t instanceof Op) || ((Op) t).dead) return KM_ERROR_INVALID_OPERATION_HANDLE;
        Op o = (Op) t;
        o.dead = true;
        byte[] r;
        try {
            byte[] head = feed(o, a == null ? null : a.getBytes(KM_TAG_ASSOCIATED_DATA, null), in);
            if (o.s != null) { if (o.check) { if (!o.s.verify(sig)) return KM_ERROR_VERIFICATION_FAILED; r = new byte[0]; } else r = o.s.sign(); }
            else if (o.m != null) { r = Arrays.copyOf(o.m.doFinal(), o.bits / 8); if (o.check) { if (!MessageDigest.isEqual(r, sig)) return KM_ERROR_VERIFICATION_FAILED; r = new byte[0]; } }
            else { r = o.c.doFinal(); if (head.length > 0) { byte[] b = Arrays.copyOf(head, head.length + r.length); System.arraycopy(r, 0, b, head.length, r.length); r = b; } }
        } catch (SignatureException e) { if (o.check) return KM_ERROR_VERIFICATION_FAILED; return wrong("sign", e); } catch (GeneralSecurityException e) { return why(e); }
        cb.onFinished(new OperationResult(OK, t, 0, in == null ? 0 : in.length, r, new KeymasterArguments()));
        return OK;
    }
    public int abort(IKeystoreResponseCallback cb, IBinder t) throws RemoteException { if (t instanceof Op) ((Op) t).dead = true; cb.onFinished(said(OK)); return OK; }
}
