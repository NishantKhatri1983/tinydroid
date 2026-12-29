"""Build a local 12L framework overlay. Keep ARM64 native support from an existing TinyDroid image."""
import argparse
import hashlib
import io
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

from dissect.extfs import ExtFS
from sysroot import Disk, system

TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
import mkimage

# Only bytecode and Android resources are architecture independent. Never copy x86 ELF files.
DIGEST = '133b8c32651df60635cb9f3ea39ae2f2344a6cbc'
ARM_DIGEST = '1fc9d5772e39316396b6fe035e5f96a4dc6945cb'
SYSTEM = 'ext framework framework-graphics telephony-common voip-common ims-common'.split()
MODULES = {
    'art': 'core-oj core-libart okhttp bouncycastle apache-xml',
    'i18n': 'core-icu4j',
    'appsearch': 'framework-appsearch',

    'ipsec': 'android.net.ipsec.ike',
    'media': 'updatable-media',
    'mediaprovider': 'framework-mediaprovider',
    'os.statsd': 'framework-statsd',
    'permission': 'framework-permission framework-permission-s',
    'scheduling': 'framework-scheduling',
    'sdkext': 'framework-sdkextensions',
    'tethering': 'framework-connectivity framework-tethering',
    'wifi': 'framework-wifi',
}


def extract(fs, work, notices, arm):
    def save(node, path):
        with node.open() as src, path.open('wb') as dst:
            shutil.copyfileobj(src, dst)
    for name in SYSTEM + ['org.apache.http.legacy']:
        save(fs.get('/system/framework/' + name + '.jar'), work / (name + '.jar'))
    save(fs.get('/system/framework/framework-res.apk'), work / 'framework-res.apk')
    save(fs.get('/system/build.prop'), work / 'build.prop')
    modules = fs.get('/system/apex').listdir()
    for mod, names in MODULES.items():
        base = 'com.android.' + mod
        compressed = base + '.capex' in modules
        node = modules[base + ('.capex' if compressed else '.apex')]
        with node.open() as raw, zipfile.ZipFile(raw) as outer:
            payload = io.BytesIO(outer.read('original_apex')) if compressed else raw
            with zipfile.ZipFile(payload) as apex:
                if 'assets/NOTICE.html.gz' in apex.namelist():
                    (notices / (base + '.html.gz')).write_bytes(apex.read('assets/NOTICE.html.gz'))
                with io.BytesIO(apex.read('apex_payload.img')) as data:
                    module = ExtFS(data)
                    if mod == 'i18n':
                        save(module.get('/etc/icu/icudt68l.dat'), work / 'icudt68l.dat')
                        if arm:
                            # Some video players dynamically load ICU by SONAME.
                            dest = work / 'image/system/lib64'
                            for lib in ['libicuuc.so', 'libicui18n.so', 'libandroidicu.so']:
                                save(module.get('/lib64/' + lib), dest / lib)
                            save(fs.get('/system/lib64/libbase.so'), dest / 'libbase.so')
                    for name in names.split():
                        save(module.get('/javalib/' + name + '.jar'), work / (name + '.jar'))


def conscrypt(package, tmp, notices):
    # Conscrypt must match the JNI library shipped in the ARM64 base. The 12L
    # provider has a different native interface and cannot be mixed with it.
    with package.open('rb') as f:
        if hashlib.file_digest(f, 'sha1').hexdigest() != '5e115eb1dd616b7b9bb933ffdb3fa0a00630971b':
            raise ValueError('Expected the AOSP ATD x86_64 API 30 revision 2 package')
    with zipfile.ZipFile(package) as z, z.open('x86_64/system.img') as raw:
        d = Disk(raw)
        start, size = system(d)
        d.save(start, size, tmp / 'system30.img')
    with (tmp / 'system30.img').open('rb') as f:
        fs = ExtFS(f)
        node = fs.get('/system/apex/com.android.conscrypt.apex')
        with node.open() as src, zipfile.ZipFile(src) as z:
            with io.BytesIO(z.read('apex_payload.img')) as data:
                jar = ExtFS(data).get('/javalib/conscrypt.jar')
                (tmp / 'conscrypt.jar').write_bytes(jar.open().read())
            if 'assets/NOTICE.html.gz' in z.namelist():
                (notices / 'com.android.conscrypt.html.gz').write_bytes(z.read('assets/NOTICE.html.gz'))


def install_icu(src, icu):
    # Use one ICU version for both the Rust runtime and the Java framework.
    for old in ['icudt66l.dat', 'world66l.dat', 'translit66l.dat']:
        (icu / old).unlink(missing_ok=True)
    mkimage.prune_icu(src, icu / src.name, ['en', 'in'])
    head, items = mkimage.icu_items(src)
    other = [item for item in items if mkimage.icu_first(item[0].split('/', 1)[1], ['en', 'in']) is False]
    mkimage.icu_write(icu / 'world68l.dat', head, other)
    # The API 30 base's ICU 66 resources cannot serve ICU4J 68.
    rules = [item for item in items if item[0].startswith('icudt68l/translit/')]
    if not any(name == 'icudt68l/translit/root.res' for name, _ in rules):
        raise ValueError('missing ICU 68 transliteration data')
    mkimage.icu_write(icu / 'translit68l.dat', head, rules)


def build(args, tmp):
    with args.package.open('rb') as f:
        digest = hashlib.file_digest(f, 'sha1').hexdigest()
        if digest not in (DIGEST, ARM_DIGEST):
            raise ValueError('Expected AOSP ATD API 32 revision 1 (ARM64 or x86_64)')
        arch = 'arm64-v8a' if digest == ARM_DIGEST else 'x86_64'
    image = tmp / 'image'
    notices = image / 'notices-api32'
    shutil.copytree(args.base, image, symlinks=True)
    notices.mkdir()
    conscrypt(args.provider, tmp, notices)
    with zipfile.ZipFile(args.package) as archive:
        (notices / 'NOTICE.txt').write_bytes(archive.read(arch + '/NOTICE.txt'))
        with archive.open(arch + '/system.img') as raw:
            d = Disk(raw)
            start, size = system(d)
            d.save(start, size, tmp / 'system.img')
    with (tmp / 'system.img').open('rb') as f:
        extract(ExtFS(f), tmp, notices, arch == "arm64-v8a")
    fw = image / 'system/framework'
    icu = image / 'apex/com.android.i18n/etc/icu'
    install_icu(tmp / 'icudt68l.dat', icu)
    for pattern in ['classes*.dex', '*.idx', 'words.arsc']:
        for old in fw.glob(pattern):
            old.unlink()
    jars = sorted(j for j in tmp.glob('*.jar') if j.name != 'org.apache.http.legacy.jar')
    subprocess.run(['java', '-Xmx5g', '-cp', args.d8, 'com.android.tools.r8.D8',
                    '--release', '--min-api', '32', '--android-platform-build',
                    '--no-desugaring', '--output', fw, *jars], check=True)
    with zipfile.ZipFile(fw / 'framework.jar', 'w', zipfile.ZIP_DEFLATED) as out:
        seen = set()
        for jar in jars:
            with zipfile.ZipFile(jar) as z:
                for n in z.namelist():
                    if n in seen or n.endswith(('.dex', '/')) or n.startswith('META-INF/') or '/geocoding/' in n:
                        continue
                    seen.add(n)
                    out.writestr(n, z.read(n))
    shutil.copyfile(tmp / 'org.apache.http.legacy.jar', fw / 'org.apache.http.legacy.jar')
    mkimage.prune_apk(tmp / 'framework-res.apk', fw / 'framework-res.apk', ['en', 'in'], 320, 480)
    subprocess.run([sys.executable, TOOLS / 'words.py', image], check=True)
    # Only import framework version properties. Device identity and native ABI belong to TinyDroid.
    prop = image / 'system/build.prop'
    versions = dict(l.split('=', 1) for l in (tmp / 'build.prop').read_text().splitlines()
                    if l.startswith(('ro.build.version.', 'ro.system.build.version.')))
    if versions.get('ro.build.version.sdk') != '32':
        raise ValueError('wrong Android platform')
    lines = [l for l in prop.read_text().splitlines() if l.partition('=')[0] not in versions]
    prop.write_text('\n'.join(lines + [k + '=' + v for k, v in versions.items()]) + '\n')
    subprocess.run([sys.executable, TOOLS / 'arrange.py', image], check=True)
    services(image, tmp, args.d8, args.android)
    image.rename(args.out)


def services(image, tmp, d8, android):
    fw = image / 'system/framework'
    stubs = tmp / 'stubs.jar'
    subprocess.run([sys.executable, TOOLS / 'dev/dexstub.py', stubs,
                    *sorted(fw.glob('classes*.dex'))], check=True)
    classes = tmp / 'services'
    classes.mkdir()
    # The two AIDL revisions have incompatible method signatures. Keep the
    # API 30 service build intact and compile the 12L adaptation in isolation.
    tree = tmp / 'src'
    for src in (TOOLS.parent / 'java').rglob('*.java'):
        dst = tree / src.relative_to(TOOLS.parent)
        dst.parent.mkdir(exist_ok=True, parents=True)
        dst.write_bytes(src.read_bytes().replace(b'\r\n', b'\n'))
    env = dict(os.environ, GIT_CEILING_DIRECTORIES=str(tmp.resolve()))
    subprocess.run(['git', 'apply', '--no-index', TOOLS / 'dev/api32-services.patch'],
                   cwd=tree, env=env, check=True)
    shutil.copyfile(TOOLS / 'dev/api32/Keys.java', tree / 'java/tinydroid/Keys.java')
    sources = sorted(str(f) for f in tree.rglob('*.java'))
    subprocess.run(['javac', '-encoding', 'UTF-8', '-nowarn', '-g:source,lines', '--release', '8',
                    '-cp', os.pathsep.join(map(str, [stubs, android])), '-d', classes, *sources], check=True)
    jar = tmp / 'services.jar'
    subprocess.run(['jar', 'cf', jar, '-C', classes, '.'], check=True)
    out = tmp / 'services.zip'
    subprocess.run(['java', '-cp', d8, 'com.android.tools.r8.D8', '--release', '--min-api', '32',
                    '--lib', stubs, '--output', out, jar], check=True)
    with zipfile.ZipFile(out) as z:
        if 'classes2.dex' in z.namelist():
            raise ValueError('service layer must fit into a single DEX')
        (fw / 'tinydroid.dex').write_bytes(z.read('classes.dex'))
    subprocess.run([sys.executable, TOOLS / 'arrange.py', fw / 'tinydroid.dex'], check=True)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ['package', 'provider', 'base', 'd8', 'android', 'out']:
        p.add_argument(arg, type=Path)
    args = p.parse_args()
    if args.out.exists() or args.base.resolve() in args.out.resolve().parents:
        p.error('use a new output directory outside the base image')
    with tempfile.TemporaryDirectory(dir=args.out.resolve().parent) as folder:
        build(args, Path(folder))
