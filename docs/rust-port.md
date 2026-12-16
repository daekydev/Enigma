# Minecraft Java -> Rust (native client) yol haritasi

Hedef: Minecraft Java Edition'i Java/JVM olmadan, Rust ile calisan ve
Android telefon/tabletlerde dokunmatik oynanabilen bir istemciye donusturmek.

Bu, enigma launcher'in (JVM calistirma) yerini alan ayri bir yon. Calisma
asamali: her adimda derlenen, test edilen bir parca eklenir.

## Ornek projeler (arastirma)

| Proje | Lisans | Ne yapiyor |
| --- | --- | --- |
| [Horizon](https://github.com/horizon-rust/horizon) | LGPL-3.0 | Minecraft 26.3'un Rust ile bastan yazilmis istemcisi; wgpu + winit |
| [Starling](https://github.com/starling-client/starling) | - | Horizon'un Android portu (Vulkan, dokunmatik kontrol, `.hmod` mod) |
| [Pomme](https://github.com/PommeMC/Client) | GPL-3.0 | Rust + Vulkan istemci; 1.20 - 26.3 sunucularina baglanir |
| [Torch](https://github.com/torch-client/torch-client) | AGPL-3.0 | Rust istemci; 26.x + 1.21.11, Android varyanti var |

Ortak mimari: `wgpu` (Vulkan/GLES), `winit` (pencere + girdi), chunk tabanli
voxel dunya, 16x16x16 bolumler, komsu-yuz eleme (culling) ile mesh uretimi,
Mojang'a ait surum/asset dosyalarini kullanicinin kendi kopyasindan indirme.

## Bu depodaki adimlar

- [x] **Adim 1 - `enigma-game` cekirdegi** (bu commit)
  - Blok tablosu (`block.rs`)
  - 16x16x16 bolumlu chunk saklama (`chunk.rs`)
  - Chunk haritasi + deterministik arazi uretimi (`world.rs`)
  - Yuz eleyen chunk mesher, vertex/uv/normal (`mesh.rs`)
  - Oyuncu fizigi, AABB carpismasi, yurume/ziplama, raycast (`player.rs`)
  - Platformdan bagimsiz girdi durumu (`input.rs`), `Game` dongusu (`lib.rs`)
  - 14 birim testi: `cargo test -p enigma-game`
- [x] **Adim 2 - Renderer**: `enigma-native/src/game.rs` mevcut EGL/GLES
  yuzeyinde chunk mesh'lerini cizer; 16 katmanli prosedurel blok atlasi,
  derinlik testi, arka yuz eleme ve yonlu golgelendirme. (`gles` ve Zink
  masaustu GL icin ayri shader surumleri.)
- [x] **Adim 3 - Android girdi**: mevcut `touch.rs` yerlesimi (joystick, bakis
  surukleme, ates/kullan/zipla/egil/kos tuslari, hotbar) `enigma_game::Input`
  ve blok kirma/koymaya baglandi; launcher'a "RUST OYUNU (native)" dugmesi
  eklendi. Java runtime ve oyun dosyasi gerekmez.
- [x] **Adim 4 - Java dunya dosyalari**: `nbt.rs` (NBT okuyucu/yazici,
  gzip/zlib), `anvil.rs` (`level.dat` bilgisi, `.mca` bolge dosyasi, 1.18+
  `block_states` paleti ve eski `Blocks` bicimi). Blok adlari native tabloya
  eslenir. Testler sentetik dosyalarla dogrulandi. Native mod, `game_dir/saves`
  altinda `level.dat` bulursa dunyayi yukler; bulamazsa arazi uretir.
- [ ] **Adim 5 - Asset yukleme**: kullanicinin kendi Minecraft kurulumundan
  `assets/indexes/*.json` + `assets/objects/*` dosyalarindan blok atlasi.
- [ ] **Adim 6 - Oyunlasma**: envanter/hotbar, moblar, agiz/el, ses, arayuz,
  ag (sunucuya baglanma) ve mod destegi.

## Neden sifirdan?

Mevcut JVM tabanli launcher Android'de GL baglami ve LWJGL uyumlulugu
sorunlariyla surekli kiriliyor. Native Rust istemci Java calisma zamanina,
LWJGL'e ve GL cevirisine ihtiyac duymaz.
