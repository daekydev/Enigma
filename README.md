# Enigma

Android uzerinde Minecraft Java surumunu calistirmak icin Rust ile yazilmis bir
launcher. PojavLauncher kodu kullanilmaz. Kendi pencere, girdi ve baslatma
katmani Rust'tadir.

## Ne var

| Katman | Dil | Durum |
| --- | --- | --- |
| Surum listesi, kutuphane ve asset indirme, sha1 dogrulama | Rust (`enigma-core`) | Calisiyor, host'ta test edildi |
| Fabric / Quilt profil kurulumu | Rust | Yazildi, test edilmedi |
| Launch komut satiri (classpath, JVM argumanlari, asset index) | Rust | Yazildi, `cargo check` gecti |
| EGL/GLES yuzeyi, Android `Surface` | Rust | Yazildi, cihazda test edilmedi |
| GLFW 3 ABI (`libglfw.so` yerine `libenigma.so`) | Rust | 120+ sembol, cihazda test edilmedi |
| Dokunmatik kontroller (joystick, bakis, tuslar, hotbar) | Rust + GLES cizim | Yazildi, cihazda test edilmedi |
| JVM baslatma (`JNI_CreateJavaVM`, `libjvm.so` icinden `dlopen` ile) | Rust | Yazildi, cihazda test edilmedi |
| `libopenal.so` yerine sessiz stub | Rust | Ses yok, oyunun acilmasi icin |
| Launcher arayuzu, mod yonetimi, JRE kurulumu | Kotlin | Yazildi, derlenmedi |
| APK build | GitHub Actions | `.github/workflows/android.yml` |

## Mimari

```
Kotlin (launcher UI, SurfaceView)
   |
   | JNI  (dev.enigma.launcher.Native)
   v
libenigma.so  (Rust, tek kutuphane)
   |- egl.rs      EGL/GLES yuzeyi, ANativeWindow
   |- glfw.rs     GLFW 3 ABI -> Android pencere + dokunmatik girdi
   |- touch.rs    joystick / bakis / tus yerlesimi ve esleme
   |- overlay.rs  kontrollerin GLES ile cizimi (glfwSwapBuffers icinde)
   |- glshim.rs   GL -> GLES yonlendirme (istege bagli)
   |- openal.rs   sessiz OpenAL yerine gecen stub
   |- jvm.rs      libjvm.so yukleme ve Minecraft main cagrisi
   |- bridge.rs   JNI giris noktalari
   |
   v
enigma-core  (saf Rust, Android'den bagimsiz)
   |- manifest.rs  version_manifest, version json, kurallar, inheritsFrom
   |- launch.rs    JVM + oyun argumanlari, classpath, natives
   |- meta.rs      indirme akisi, Fabric/Quilt profili
   |- download.rs  paralel indirme, sha1
   |- auth.rs      cevrimdisi hesap (Microsoft icin iskelet)
   |- config.rs    kullanici ayarlari
   |- options.rs   options.txt zorunlu degerleri (chunk, FPS, grafik)
```

Minecraft hala Java bytecode'dur; bu yuzden cihazda bir Android OpenJDK calisir.
Rust'un sahiplendigi kisim JVM'in disinda kalan her seydir: pencere, EGL,
girdi, dokunmatik kontroller, indirme ve baslatma. Istek bu yonde
"native port" olarak yorumlandi. Minecraft'in tum render kodunu yeniden yazmak
ayri bir yillik projedir.

## APK build (GitHub Actions)

`main` dalina push et, ya da Actions > **Android APK** > *Run workflow*.
Artifact: `enigma-debug-apk`.

Build su adimlari yapar:

1. NDK 26.3 + Android 34 kurar.
2. `cargo ndk` ile `libenigma.so` derler (arm64-v8a, x86_64).
3. Istege bagli Java runtime ve LWJGL native dosyalarini APK'ya koyar.
4. `gradle assembleDebug` ile APK uretir.

### APK'nin Minecraft acmasi icin gereken iki dis parca

Bunlar telif ve boyut nedeniyle depoda tutulmaz. Repo ayarlarinda
**Settings > Secrets and variables > Actions > Variables** altina ekle:

| Degisken | Icerik | Nereye konur |
| --- | --- | --- |
| `JRE_URL` | arm64 Android OpenJDK arsivi (`.tar.xz` / `.tar.gz`) | `assets/jre/` (icinde `lib/server/libjvm.so`) |
| `LWJGL_NATIVES_URL` | LWJGL 3 native `.zip` (Android icin derlenmis, en az `liblwjgl.so`) | `assets/natives/` |

Degiskenler bos ise APK yine uretilir ve launcher acilir.

### Java calisma zamani (uygulama kendi indirir)

**Java indir** dugmesi surum listesi acar. Uygulama telefonun islemcisini
(`arm64`, `arm`, `x86`, `x86_64`) kendisi bulur ve o islemciye uygun dosyayi
indirir, `files/jre/` altina acar:

| Java | Hangi Minecraft surumleri |
| --- | --- |
| Java 8 | 1.16.5 ve alti |
| Java 17 | 1.17 - 1.20.4 |
| Java 21 | 1.20.5 ve ustu |
| Java 25 | en yeni, yalnizca arm64 / arm |

Dosyalar `AngelAuraMC/angelauramc-openjdk-build` deposunun surumlerinden
gelir (`jre8-android-arm64.tar.xz` gibi). Secilen oyun surumune gore dogru
Java surumu listede "onerilen" olarak isaretlenir.

Elle kurmak da mumkun: **Dosyadan kur** bir `.zip` / `.tar.xz` secmene izin
verir, **Indirme adresinden kur** bir URL alir. Arsiv icinde `libjvm.so`
olmali. Ya da dosyalari dogrudan koy:
`/sdcard/Android/data/dev.enigma.launcher/files/jre/`.

## Launcher ozellikleri

### Oyun ayarlari (zorla yaz)

Her baslatmada `files/game/options.txt` dosyasina su degerler yazilir. Oyun
icinde degistirsen bile bir sonraki acilista launcher'in degeri gecerli olur:

| Ayar | Ne yapar |
| --- | --- |
| Gorunum mesafesi | Kac chunk ilerisi cizilir (`renderDistance`) |
| Simulasyon mesafesi | Kac chunk'ta mob/redstone isler (`simulationDistance`) |
| Kare siniri | `maxFps`; 260 = sinirsiz |
| Grafik | `graphicsMode`: hizli / guzel / fantezi |
| Optimize et | AO, bulut, golge, parca ve mipmap kapatir; JVM GC ayarlarini ekler |
| Isleme cozunurlugu | Oyunu yuzeyin %40-%100'unde cizer, GPU buyutur; FPS artar |
| Pencere cozunurlugu | `--width` / `--height` oyun argumanlari |

### Surum ve yukleyici indirme

**Surumu indir (arka planda)** dugmesi secilen oyun surumunu, yukleyiciyi,
kutuphaneleri ve asset dosyalarini indirir; oyunu baslatmaz. Indirme sirasinda
uygulamayi arka plana alabilirsin: islem durmaz ve ilerleme bildirimde gorunur.
Bildirime dokunmak launcher'i geri getirir.

Yukleyici secimi `vanilla`, `fabric`, `quilt`. Secilen oyun surumu icin yukleyicinin
kendi meta sunucusundan surum listesi alinir (**Yukleyici surumu**). Liste bos
kalirsa en son surum kullanilir.

### Performans modu (sabit 60 FPS)

**Performans modu** tek tikla dusuk RAM'li telefonlar icin ayar yapar:

gorunum mesafesi 8, simulasyon 5, FPS siniri 60, isleme cozunurlugu %70, grafik
hizli. Ayrica su isler yapilir:

| Katman | Ne yapar |
| --- | --- |
| `options.txt` | AO, yumusak isik, bulut, golge, mipmap ve parca sayisini kapatir; vsync'i kapatir; FPS'i 60'a sinirlar |
| JVM | G1 bolge boyutu heap'e gore (kucuk heap = kucuk bolge), 40 ms hedef duraklama, string tekilleştirme, `UsePerfData` kapali |
| Native | `glfwSwapBuffers` kare hizlandirici: kalan kare suresini uyur, boylece kareler duzenli gelir |
| Cizim | Dokunmatik katman her karede yeni bellek ayirmaz; kontroller gizliyken hic cizilmez |

RAM kaydiricisi cihazin toplam RAM'inin dortte birini gecmez.

### Mod yonetimi

**Mod yonetimi** dugmesi `files/game/mods` klasorunu listeler. Her mod icin:

* **Mod ekle**: telefondan bir `.jar` secer ve klasore kopyalar.
* **Kapat / Ac**: dosyayi `.jar.disabled` olarak yeniden adlandirir. Oyun
  kapali modu yuklemez.
* **Sil**: dosyayi kaldirir.

Modlar icin surum seciminde `fabric` veya `quilt` yukleyici gerekir.

## Cihazda test

1. APK'yi kur, ac.
2. Kullanici adi, surum, mod yukleyici (vanilla/fabric/quilt) sec.
3. RAM ve kontrol boyutunu ayarla. Dosyalari onceden indirmek icin
   **Surumu indir** dugmesini kullan; indirme arka planda ve bildirimde surer.
4. **BASLAT**. Ilk acilista eksik dosyalar iner (yuzlerce MB).
5. Log: `adb logcat -s Enigma` ve `files/game/logs/latest.log`.

Kontroller: sol alt sanal joystick, sag yarida surukleme = bakis, sag
kumedeki yuvarlak tuslar = saldiri / zipla / kullan / egil / kos, ust seritte
hotbar, sag ustte perspektif (F5) ve ESC.

## Bilinen eksikler (siralı)

1. **LWJGL native'lari**: Android icin derlenmis `liblwjgl.so` gerekir. Bu
   depoda uretilmez, CI degiskeni ile eklenir.
2. **Masaustu GL cevirisi**: Minecraft 1.17+ GL 3.2 ister. `renderer = zink`
   Mesa'nin `libEGL_mesa.so` + `libzink_dri.so` dosyalarini kullanir ve Vulkan
   uzerinden masaustu OpenGL verir (CI arm64 surumunu APK'ya paketler). Zink
   yuklenemezse veya cihazda Vulkan yoksa `gles` yoluna donulur. `renderer =
   gl4es` secenegi `libgl4es.so`'yu arar; bu dosya depoda yoktur.
3. **Ses**: OpenAL stub sessizdir. AAudio'ya baglanmasi gerekir.
4. **Microsoft hesabi**: sadece cevrimdisi hesap var.
5. **Forge/NeoForge**: yuklenmiyor. Bu yukleyiciler kurulum jar'ini calistirip
   `client-extra` / srg jar'larini uretir; cihazda ikinci bir JVM calistirmak
   gerekir, o yuzden simdilik yalnizca Fabric ve Quilt var.
6. **Dokunmatik kontrol duzeni**: cihazda gorulmedi, ilk testte ayar gerekir.

## Yerel kontrol

```bash
cargo check -p enigma-core
cargo check -p enigma-native      # host'ta tipler kontrol edilir
```

APK uretimi NDK ister:

```bash
cargo ndk -t arm64-v8a -o android/app/src/main/jniLibs build --release
gradle -p android assembleDebug
```

## Lisans

GPL-3.0. Minecraft, Mojang/Microsoft'in tescilli yazilimidir. Bu proje oyun
dosyalarini dagitmaz, yalnizca indirir.
