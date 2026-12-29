package tinydroid;

import android.hardware.security.keymint.*;
import android.os.Parcel;
import android.os.ServiceSpecificException;
import android.security.keymaster.KeymasterArguments;
import android.system.keystore2.*;
import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.math.BigInteger;
import java.security.spec.ECGenParameterSpec;
import java.security.spec.RSAKeyGenParameterSpec;
import javax.security.auth.x500.X500Principal;
import com.android.internal.org.bouncycastle.x509.X509V3CertificateGenerator;
import com.android.internal.org.bouncycastle.asn1.*;
import com.android.internal.org.bouncycastle.asn1.x500.X500Name;
import com.android.internal.org.bouncycastle.asn1.x509.AlgorithmIdentifier;
import com.android.internal.org.bouncycastle.asn1.x509.SubjectPublicKeyInfo;
import com.android.internal.org.bouncycastle.asn1.x509.Time;
import com.android.internal.org.bouncycastle.asn1.x509.V3TBSCertificateGenerator;
import java.security.*;
import java.util.*;
import tinydroid.KeyOps.Key;
import tinydroid.KeyOps.Op;
import static android.hardware.security.keymint.ErrorCode.*;
import static tinydroid.KeyOps.*;

/** Android 12L Keystore2. Only the software security level is implemented. */
public final class Keys extends IKeystoreService.Stub {
    private static boolean ordered;

    // Called before the framework constructs the provider list, as on API 30.
    static Object providers() throws Exception {
        if (!ordered) {
            ordered = true;
            int n = 1;
            ArrayList<String> names = new ArrayList<>();
            for (String p; (p = Security.getProperty("security.provider." + n)) != null; n++) {
                if (p.endsWith(".BouncyCastleProvider")) names.add("android.security.keystore2.AndroidKeyStoreBCWorkaroundProvider");
                names.add(p);
            }
            names.add("android.security.keystore2.AndroidKeyStoreProvider");
            for (int i = 0; i < names.size(); i++) Security.setProperty("security.provider." + (i + 1), names.get(i));
        }
        java.lang.reflect.Method m = sun.security.jca.ProviderList.class.getDeclaredMethod("fromSecurityProperties");
        m.setAccessible(true);
        return Safe.first(m.invoke(null));
    }

    private static ServiceSpecificException error(int code) { return new ServiceSpecificException(code); }
    private static native byte[] protect(byte[] data, boolean open);
    private static File dir() { return new File("/data/user_de/0/" + Pm.get().app.packageName, "keystore2"); }
    private static File file(String alias) {
        try {
            byte[] digest = MessageDigest.getInstance("SHA-256", "AndroidOpenSSL").digest(alias.getBytes("UTF-8"));
            StringBuilder name = new StringBuilder();
            for (byte b : digest) name.append(Character.forDigit(b >> 4 & 15, 16)).append(Character.forDigit(b & 15, 16));
            return new File(dir(), name.toString());
        } catch (Exception e) { throw error(ResponseCode.SYSTEM_ERROR); }
    }

    private static final class Entry {
        Key key = new Key();
        long id, time;
        byte[] certificate;
        KeyParameter[] params;
        KeyMetadata metadata() {
            KeyMetadata m = new KeyMetadata();
            m.key = new KeyDescriptor();
            m.key.domain = Domain.KEY_ID;
            m.key.nspace = id;
            m.certificate = certificate;
            m.keySecurityLevel = SecurityLevel.SOFTWARE;
            m.modificationTimeMs = time;
            m.authorizations = new Authorization[params.length];
            for (int i = 0; i < params.length; i++) {
                Authorization a = new Authorization();
                a.securityLevel = SecurityLevel.SOFTWARE;
                a.keyParameter = params[i];
                m.authorizations[i] = a;
            }
            return m;
        }
        void save() {
            Parcel p = Parcel.obtain();
            File dst = file(key.name), tmp = new File(dst + ".new");
            try {
                p.writeInt(1);
                p.writeString(key.name);
                p.writeLong(id);
                p.writeLong(time);
                p.writeTypedArray(params, 0);
                p.writeByteArray(certificate);
                p.writeByteArray(key.pub);
                p.writeByteArray(key.raw);
                byte[] clear = p.marshall();
                byte[] sealed;
                try { sealed = protect(clear, false); }
                finally { Arrays.fill(clear, (byte) 0); }
                if (sealed == null) throw error(ResponseCode.SYSTEM_ERROR);
                dir().mkdirs();
                Files.write(tmp.toPath(), sealed);
                if (!tmp.renameTo(dst)) throw error(ResponseCode.SYSTEM_ERROR);
            } catch (IOException e) { throw error(ResponseCode.SYSTEM_ERROR); }
            finally { tmp.delete(); p.recycle(); }
        }
    }

    private static Entry load(File f) {
        Parcel p = Parcel.obtain();
        try {
            if (f.length() > 1024 * 1024) throw error(ResponseCode.VALUE_CORRUPTED);
            byte[] b = protect(Files.readAllBytes(f.toPath()), true);
            if (b == null) throw error(ResponseCode.VALUE_CORRUPTED);
            p.unmarshall(b, 0, b.length);
            Arrays.fill(b, (byte) 0);
            p.setDataPosition(0);
            if (p.readInt() != 1) throw error(ResponseCode.VALUE_CORRUPTED);
            Entry e = new Entry();
            e.key.name = p.readString();
            if (!file(e.key.name).equals(f)) throw error(ResponseCode.VALUE_CORRUPTED);
            e.id = p.readLong();
            e.time = p.readLong();
            e.params = p.createTypedArray(KeyParameter.CREATOR);
            e.certificate = p.createByteArray();
            e.key.pub = p.createByteArray();
            e.key.raw = p.createByteArray();
            e.key.may = arguments(e.params);
            return e;
        } catch (IOException e) { throw error(ResponseCode.SYSTEM_ERROR); }
        finally { p.recycle(); }
    }
    private static void app(int domain, long ns) {
        if (domain != Domain.APP || ns != -1) throw error(ResponseCode.PERMISSION_DENIED);
    }
    private static File[] files() {
        File[] all = dir().listFiles(f -> f.isFile() && f.getName().length() == 64);
        return all == null ? new File[0] : all;
    }
    private static Entry find(KeyDescriptor d) {
        if (d.domain == Domain.KEY_ID) {
            for (File f : files()) {
                Entry e = load(f);
                if (e.id == d.nspace) return e;
            }
        } else {
            app(d.domain, d.nspace);
            if (d.alias == null) throw error(INVALID_ARGUMENT);
            File f = file(d.alias);
            if (f.exists()) return load(f);
        }
        throw error(ResponseCode.KEY_NOT_FOUND);
    }

    private final Level level = new Level();
    public int getInterfaceVersion() { return IKeystoreService.VERSION; }
    public String getInterfaceHash() { return IKeystoreService.HASH; }
    public IKeystoreSecurityLevel getSecurityLevel(int requested) {
        // Android routes ordinary non-StrongBox requests through the default backend.
        if (requested != SecurityLevel.TRUSTED_ENVIRONMENT && requested != SecurityLevel.SOFTWARE)
            throw error(HARDWARE_TYPE_UNAVAILABLE);
        return level;
    }
    public synchronized KeyEntryResponse getKeyEntry(KeyDescriptor d) {
        KeyEntryResponse r = new KeyEntryResponse();
        r.metadata = find(d).metadata();
        r.iSecurityLevel = level;
        return r;
    }
    public synchronized void deleteKey(KeyDescriptor d) {
        if (!file(find(d).key.name).delete()) throw error(ResponseCode.SYSTEM_ERROR);
    }
    public synchronized KeyDescriptor[] listEntries(int domain, long ns) {
        app(domain, ns);
        ArrayList<KeyDescriptor> entries = new ArrayList<>();
        for (File f : files()) {
            KeyDescriptor d = new KeyDescriptor();
            d.domain = domain;
            d.nspace = ns;
            d.alias = load(f).key.name;
            entries.add(d);
        }
        return entries.toArray(new KeyDescriptor[0]);
    }
    public KeyDescriptor grant(KeyDescriptor k, int uid, int what) { throw error(ResponseCode.PERMISSION_DENIED); }
    public void ungrant(KeyDescriptor k, int uid) { throw error(ResponseCode.PERMISSION_DENIED); }
    public void updateSubcomponent(KeyDescriptor d, byte[] cert, byte[] chain) { throw error(UNIMPLEMENTED); }

    private static KeyParameter parameter(int tag, KeyParameterValue v) {
        KeyParameter p = new KeyParameter();
        p.tag = tag; p.value = v;
        return p;
    }
    /** Convert KeyMint values to the shared Conscrypt adapter. Reject unsupported policy tags. */
    private static KeymasterArguments arguments(KeyParameter[] params) {
        KeymasterArguments a = new KeymasterArguments();
        for (KeyParameter p : params) {
            KeyParameterValue v = p.value;
            switch (p.tag) {
                case Tag.ALGORITHM: a.addEnum(p.tag, v.getAlgorithm()); break;
                case Tag.EC_CURVE: a.addEnum(p.tag, v.getEcCurve()); break;
                case Tag.RSA_PUBLIC_EXPONENT: a.addUnsignedLong(p.tag, KeymasterArguments.toUint64(v.getLongInteger())); break;
                case Tag.RSA_OAEP_MGF_DIGEST:
                    if (v.getDigest() != Digest.SHA1) throw error(UNSUPPORTED_MGF_DIGEST);
                    break;
                case Tag.ORIGIN: a.addEnum(p.tag, v.getOrigin()); break;
                case Tag.PURPOSE: a.addEnum(p.tag, v.getKeyPurpose()); break;
                case Tag.BLOCK_MODE: a.addEnum(p.tag, v.getBlockMode()); break;
                case Tag.DIGEST: a.addEnum(p.tag, v.getDigest()); break;
                case Tag.PADDING: a.addEnum(p.tag, v.getPaddingMode()); break;
                case Tag.NO_AUTH_REQUIRED: case Tag.CALLER_NONCE:
                    if (!v.getBoolValue()) throw error(INVALID_ARGUMENT);
                    a.addBoolean(p.tag); break;
                case Tag.MIN_MAC_LENGTH: case Tag.MAC_LENGTH: case Tag.KEY_SIZE:
                    a.addUnsignedInt(p.tag, v.getInteger()); break;
                case Tag.NONCE: a.addBytes(p.tag, v.getBlob()); break;
                case Tag.ACTIVE_DATETIME: case Tag.ORIGINATION_EXPIRE_DATETIME:
                case Tag.USAGE_EXPIRE_DATETIME: case Tag.CREATION_DATETIME:
                    a.addDate(p.tag, new Date(v.getDateTime())); break;
                default: throw error(UNSUPPORTED_TAG);
            }
        }
        return a;
    }

    private synchronized KeyMetadata make(KeyDescriptor d, KeyParameter[] params, int flags, byte[] imported) {
        app(d.domain, d.nspace);
        if (d.alias == null || d.alias.length() > 4096 || flags != 0) throw error(INVALID_ARGUMENT);
        for (KeyParameter p : params) {
            if (p.tag == Tag.ORIGIN || p.tag == Tag.NONCE || p.tag == Tag.MAC_LENGTH) throw error(INVALID_ARGUMENT);
        }
        Entry e = new Entry();
        e.key.name = d.alias;
        e.id = new SecureRandom().nextLong() & Long.MAX_VALUE;
        e.time = System.currentTimeMillis();
        ArrayList<KeyParameter> all = new ArrayList<>();
        for (KeyParameter p : params) {
            switch (p.tag) {
                case Tag.CERTIFICATE_NOT_BEFORE: case Tag.CERTIFICATE_NOT_AFTER:
                case Tag.CERTIFICATE_SERIAL: case Tag.CERTIFICATE_SUBJECT: break;
                case Tag.ATTESTATION_CHALLENGE: throw error(HARDWARE_TYPE_UNAVAILABLE);
                default: all.add(p);
            }
        }
        int origin = imported == null ? KeyOrigin.GENERATED : KeyOrigin.IMPORTED;
        all.add(parameter(Tag.ORIGIN, KeyParameterValue.origin(origin)));
        if (imported != null && !arguments(all.toArray(new KeyParameter[0])).containsTag(Tag.KEY_SIZE))
            all.add(parameter(Tag.KEY_SIZE, KeyParameterValue.integer(imported.length * 8)));
        e.params = all.toArray(new KeyParameter[0]);
        e.key.may = arguments(e.params);
        if (!e.key.may.getBoolean(Tag.NO_AUTH_REQUIRED)) throw error(HARDWARE_TYPE_UNAVAILABLE);
        int bits = (int) e.key.may.getUnsignedInt(Tag.KEY_SIZE, 0);
        switch (e.key.alg()) {
            case Algorithm.AES:
                if (bits != 128 && bits != 192 && bits != 256) throw error(UNSUPPORTED_KEY_SIZE);
                break;
            case Algorithm.HMAC:
                if (bits < 64 || bits > 1024 || bits % 8 != 0) throw error(UNSUPPORTED_KEY_SIZE);
                break;
            case Algorithm.RSA: case Algorithm.EC:
                if (imported != null) throw error(UNSUPPORTED_KEY_FORMAT);
                try { generatePair(e, params, bits); }
                catch (GeneralSecurityException ex) { throw error(wrong("generate", ex)); }
                break;
            default: throw error(UNSUPPORTED_ALGORITHM);
        }
        if (imported != null && imported.length != bits / 8) throw error(IMPORT_PARAMETER_MISMATCH);
        if (e.key.raw == null) e.key.raw = imported != null ? imported.clone() : random(bits / 8);
        try { e.save(); } finally { Arrays.fill(e.key.raw, (byte) 0); }
        return e.metadata();
    }

    // Android exposes the public key through a certificate even for keys
    // without signing permission. Its empty signature must never verify.
    private static byte[] publicOnly(PublicKey key, boolean rsa, KeyParameter[] params) throws GeneralSecurityException {
        V3TBSCertificateGenerator tbs = new V3TBSCertificateGenerator();
        AlgorithmIdentifier alg = new AlgorithmIdentifier(new ASN1ObjectIdentifier(
                rsa ? "1.2.840.113549.1.1.11" : "1.2.840.10045.4.3.2"));
        tbs.setSignature(alg);
        tbs.setSubjectPublicKeyInfo(SubjectPublicKeyInfo.getInstance(key.getEncoded()));
        for (KeyParameter p : params) {
            switch (p.tag) {
                case Tag.CERTIFICATE_SUBJECT:
                    X500Name dn = X500Name.getInstance(p.value.getBlob());
                    tbs.setIssuer(dn);
                    tbs.setSubject(dn);
                    break;
                case Tag.CERTIFICATE_NOT_BEFORE: tbs.setStartDate(new Time(new Date(p.value.getDateTime()))); break;
                case Tag.CERTIFICATE_NOT_AFTER: tbs.setEndDate(new Time(new Date(p.value.getDateTime()))); break;
                case Tag.CERTIFICATE_SERIAL: tbs.setSerialNumber(new ASN1Integer(new BigInteger(1, p.value.getBlob()))); break;
            }
        }
        try {
            return new DERSequence(new ASN1Encodable[] {
                tbs.generateTBSCertificate(), alg, new DERBitString(new byte[0])
            }).getEncoded("DER");
        } catch (IOException e) { throw new GeneralSecurityException(e); }
    }

    private static void generatePair(Entry e, KeyParameter[] params, int bits) throws GeneralSecurityException {
        boolean rsa = e.key.alg() == Algorithm.RSA;
        KeyPairGenerator g = KeyPairGenerator.getInstance(rsa ? "RSA" : "EC", "AndroidOpenSSL");
        X509V3CertificateGenerator cert = new X509V3CertificateGenerator();
        BigInteger exponent = RSAKeyGenParameterSpec.F4;
        for (KeyParameter p : params) {
            switch (p.tag) {
                case Tag.RSA_PUBLIC_EXPONENT: exponent = KeymasterArguments.toUint64(p.value.getLongInteger()); break;
                case Tag.CERTIFICATE_SUBJECT:
                    X500Principal dn = new X500Principal(p.value.getBlob());
                    cert.setIssuerDN(dn);
                    cert.setSubjectDN(dn);
                    break;
                case Tag.CERTIFICATE_NOT_BEFORE: cert.setNotBefore(new Date(p.value.getDateTime())); break;
                case Tag.CERTIFICATE_NOT_AFTER: cert.setNotAfter(new Date(p.value.getDateTime())); break;
                case Tag.CERTIFICATE_SERIAL: cert.setSerialNumber(new BigInteger(1, p.value.getBlob())); break;
            }
        }
        if (rsa) {
            if (bits < 1024 || bits > 4096) throw error(UNSUPPORTED_KEY_SIZE);
            g.initialize(new RSAKeyGenParameterSpec(bits, exponent));
        } else {
            int curve = e.key.may.getEnum(Tag.EC_CURVE, -1);
            if (bits != 224 && bits != 256 && bits != 384 && bits != 521) throw error(UNSUPPORTED_EC_CURVE);
            int expected = bits == 224 ? EcCurve.P_224 : bits == 256 ? EcCurve.P_256 :
                           bits == 384 ? EcCurve.P_384 : EcCurve.P_521;
            if (curve != -1 && curve != expected) throw error(UNSUPPORTED_EC_CURVE);
            g.initialize(new ECGenParameterSpec(bits == 256 ? "prime256v1" : "secp" + bits + "r1"));
        }
        // A self-signed certificate only, never device attestation.
        boolean canSign = e.key.may(Tag.PURPOSE, KeyPurpose.SIGN)
                && (!rsa || e.key.may(Tag.PADDING, PaddingMode.RSA_PKCS1_1_5_SIGN));
        int hash = Digest.NONE;
        for (int h : new int[]{Digest.SHA_2_256, Digest.SHA_2_384, Digest.SHA_2_512, Digest.SHA_2_224, Digest.SHA1})
            if (e.key.may(Tag.DIGEST, h)) { hash = h; break; }
        KeyPair pair = g.generateKeyPair();
        if (canSign && hash != Digest.NONE) {
            cert.setPublicKey(pair.getPublic());
            cert.setSignatureAlgorithm(digest(hash) + (rsa ? "withRSA" : "withECDSA"));
            e.certificate = cert.generate(pair.getPrivate(), "AndroidOpenSSL").getEncoded();
        } else {
            e.certificate = publicOnly(pair.getPublic(), rsa, params);
        }
        e.key.pub = pair.getPublic().getEncoded();
        e.key.raw = pair.getPrivate().getEncoded();
    }

    private final class Level extends IKeystoreSecurityLevel.Stub {
        public int getInterfaceVersion() { return IKeystoreSecurityLevel.VERSION; }
        public String getInterfaceHash() { return IKeystoreSecurityLevel.HASH; }
        public KeyMetadata generateKey(KeyDescriptor d, KeyDescriptor attest, KeyParameter[] p, int flags, byte[] entropy) {
            if (attest != null) throw error(HARDWARE_TYPE_UNAVAILABLE);
            return make(d, p, flags, null);
        }
        public KeyMetadata importKey(KeyDescriptor d, KeyDescriptor attest, KeyParameter[] p, int flags, byte[] b) {
            if (attest != null || b == null) throw error(INVALID_ARGUMENT);
            return make(d, p, flags, b);
        }
        public void deleteKey(KeyDescriptor d) { Keys.this.deleteKey(d); }
        public KeyMetadata importWrappedKey(KeyDescriptor d, KeyDescriptor by, byte[] b, KeyParameter[] p, AuthenticatorSpec[] auth) { throw error(UNIMPLEMENTED); }
        public EphemeralStorageKeyResponse convertStorageKeyToEphemeral(KeyDescriptor d) { throw error(UNIMPLEMENTED); }
        public CreateOperationResponse createOperation(KeyDescriptor d, KeyParameter[] params, boolean forced) {
            KeymasterArguments a = arguments(params), out = new KeymasterArguments();
            int purpose = one(a, Tag.PURPOSE, -1);
            Key key;
            synchronized (Keys.this) { key = find(d).key; }
            Operation operation = new Operation();
            try {
                if (purpose != KeyPurpose.SIGN && purpose != KeyPurpose.VERIFY &&
                        purpose != KeyPurpose.ENCRYPT && purpose != KeyPurpose.DECRYPT)
                    throw error(UNSUPPORTED_PURPOSE);
                if (!key.may(Tag.PURPOSE, purpose)) throw error(INCOMPATIBLE_PURPOSE);
                if (key.alg() == Algorithm.EC && purpose != KeyPurpose.SIGN && purpose != KeyPurpose.VERIFY)
                    throw error(INCOMPATIBLE_PURPOSE);
                if (key.alg() != Algorithm.AES && (purpose == KeyPurpose.SIGN || purpose == KeyPurpose.VERIFY)
                        && !key.may(Tag.DIGEST, one(a, Tag.DIGEST, Digest.NONE)))
                    throw error(INCOMPATIBLE_DIGEST);
                int code = start(operation.op, key, purpose, a, out);
                if (code != android.security.KeyStore.NO_ERROR) throw error(code);
            } catch (GeneralSecurityException e) { throw error(INVALID_ARGUMENT); }
            finally { Arrays.fill(key.raw, (byte) 0); }
            CreateOperationResponse r = new CreateOperationResponse();
            r.iOperation = operation;
            r.parameters = new KeyParameters();
            byte[] iv = out.getBytes(Tag.NONCE, null);
            r.parameters.keyParameter = iv == null ? new KeyParameter[0] :
                new KeyParameter[] { parameter(Tag.NONCE, KeyParameterValue.blob(iv)) };
            return r;
        }
    }

    private static final class Operation extends IKeystoreOperation.Stub {
        private final Op op = new Op();
        public int getInterfaceVersion() { return IKeystoreOperation.VERSION; }
        public String getInterfaceHash() { return IKeystoreOperation.HASH; }
        private void check() { if (op.dead) throw error(INVALID_OPERATION_HANDLE); }
        public synchronized void abort() { op.dead = true; }
        public synchronized void updateAad(byte[] input) {
            check();
            if (op.c == null) throw error(INVALID_ARGUMENT);
            op.c.updateAAD(input);
        }
        public synchronized byte[] update(byte[] input) {
            check();
            try { return feed(op, null, input); }
            catch (GeneralSecurityException e) { abort(); throw error(why(e)); }
        }
        public synchronized byte[] finish(byte[] input, byte[] signature) {
            check();
            op.dead = true;
            try {
                if (op.c != null) return input == null ? op.c.doFinal() : op.c.doFinal(input);
                if (op.s != null) {
                    if (input != null) op.s.update(input);
                    if (!op.check) return op.s.sign();
                    if (!op.s.verify(signature)) throw error(VERIFICATION_FAILED);
                    return new byte[0];
                }
                if (input != null) op.m.update(input);
                byte[] result = Arrays.copyOf(op.m.doFinal(), op.bits / 8);
                if (!op.check) return result;
                if (!MessageDigest.isEqual(result, signature)) throw error(VERIFICATION_FAILED);
                return new byte[0];
            } catch (GeneralSecurityException e) { throw error(why(e)); }
        }
    }
}
