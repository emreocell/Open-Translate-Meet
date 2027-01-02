<p align="center">
  <a href="#hızlı-başlangıç"><img src="docs/images/banner.webp" alt="Open Translate Meet. Kendi dilinde konuş, onları kendi dilinde duy." width="100%"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Türkçe</b>
</p>

<p align="center">
  <a href="https://github.com/emreocell/Open-Translate-Meet/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/emreocell/Open-Translate-Meet/ci.yml?branch=main&label=testler&style=flat-square&labelColor=0b0e14&color=2b5fe0" alt="Testler"></a>
  <a href="https://github.com/emreocell/Open-Translate-Meet/releases/latest"><img src="https://img.shields.io/github/v/release/emreocell/Open-Translate-Meet?label=s%C3%BCr%C3%BCm&style=flat-square&labelColor=0b0e14&color=2b5fe0" alt="Son sürüm"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/lisans-Apache--2.0-2b5fe0?style=flat-square&labelColor=0b0e14" alt="Lisans: Apache 2.0"></a>
  <a href="https://github.com/emreocell/Open-Translate-Meet/pkgs/container/open-translate-meet"><img src="https://img.shields.io/badge/Docker-ghcr.io-2b5fe0?style=flat-square&labelColor=0b0e14&logo=docker&logoColor=white" alt="Docker"></a>
  <a href="docs/BOTS.md"><img src="https://img.shields.io/badge/MCP-dahili-2b5fe0?style=flat-square&labelColor=0b0e14&logo=modelcontextprotocol&logoColor=white" alt="MCP dahili"></a>
</p>

<p align="center">
  <a href="#hızlı-başlangıç">Hızlı başlangıç</a> ·
  <a href="#özellikler">Özellikler</a> ·
  <a href="#nasıl-çalışıyor">Nasıl çalışıyor</a> ·
  <a href="#yapay-zekânı-getir">Yapay zekânı getir</a> ·
  <a href="#başka-model-kullan">Modeller</a> ·
  <a href="#belgeler">Belgeler</a>
</p>

**Open Translate Meet**, canlı tercümanı olan bir görüntülü toplantı uygulaması. Herkes dilini seçer, her zamanki gibi konuşur, diğerlerini kendi dilinde duyar ve okur.

Kendi bilgisayarında ya da sunucunda çalışır. Tek bir dosyadır, veritabanı ya da ayrı bir medya sunucusu istemez. Tek ihtiyacı, ücretsiz alabileceğin bir Gemini API anahtarıdır.

## Hızlı başlangıç

[Google AI Studio](https://aistudio.google.com/apikey) üzerinden ücretsiz bir anahtar al. Sonra birini seç:

**İndir:** sistemine uygun arşivi [son sürümden](https://github.com/emreocell/Open-Translate-Meet/releases/latest) indir, aç ve çalıştır

```sh
./otm setup    # anahtarı sorar
./otm          # http://localhost:8080 adresini aç
```

Windows'ta `./otm` yerine `.\otm` yaz.

**Ya da Docker kullan**

```sh
docker run -p 8080:8080 -p 3478:3478/udp -p 3478:3478/tcp \
  -e OTM_PUBLIC_IP=127.0.0.1 -e GEMINI_API_KEY=anahtarın \
  ghcr.io/emreocell/open-translate-meet
```

Firefox `127.0.0.1` adresine ses ve görüntü göndermez. Firefox kullanacaksan ya da başka cihazlar da katılacaksa oraya bilgisayarının kendi adresini yaz, örneğin `192.168.1.20`.

Toplantılar anahtarsız da çalışır, yalnızca tercüman olmaz. Virgülle ayırarak birkaç ücretsiz anahtar verirsen `otm` işi paylaştırır, birinin kotası dolunca diğerine geçer. Ayrıntılar: [Providers](docs/PROVIDERS.md#several-keys).

<details>
<summary><b>macOS ya da Windows dosya için uyarı veriyor</b></summary>
<br>

Programlar imzalı değil. macOS'ta `xattr -d com.apple.quarantine otm` ile bir kez izin ver. Windows'ta *Ek bilgi* ve *Yine de çalıştır* seçeneklerini kullan. Her sürümde sağlama toplamları vardır. `gh attestation verify <arşiv> --repo emreocell/Open-Translate-Meet` komutu da dosyayı GitHub'ın bu koddan derlediğini kanıtlar.

</details>

### Kendi bilgisayarından paylaş

```sh
./otm --tunnel
```

Ücretsiz Cloudflare Tunnel üzerinden herkese açık bir `https://….trycloudflare.com` adresi verir. Sunucu, alan adı ya da hesap gerekmez. [cloudflared](docs/DEPLOYMENT.md#from-your-own-computer) kurulu olmalı. Ses ve görüntü doğrudan ev yönlendiricinden geçer.

Yalnızca kendi cihazların ya da ekibin için mi? `./otm --tailscale`, sunucuya [Tailscale](docs/DEPLOYMENT.md#on-your-tailscale-network) ağında başka kimsenin açamayacağı bir `https://` adresi verir.

<details>
<summary><b>Sunucuda, kendi alan adınla</b></summary>
<br>

Alan adını sunucuya yönlendir, 80, 443 ve 3478 (UDP ve TCP) portlarını aç, alan adını vererek başlat. Sertifika kendiliğinden gelir.

```sh
OTM_DOMAIN=meet.example.com GEMINI_API_KEY=anahtarın OTM_CREATE_KEY=bir-parola ./otm
```

Docker Compose, systemd ve ters vekil sunucu için: [Deployment](docs/DEPLOYMENT.md).

</details>

<details>
<summary><b>Kendi sitenin içinde</b></summary>
<br>

```html
<script src="https://meet.example.com/embed.js" async></script>
<translate-meeting room="abc-defg-hij" name="Ada" lang="tr"></translate-meeting>
```

Önce sunucuda `OTM_EMBED_ORIGINS` ile sitene izin ver. Ayrıntılar: [Embedding](docs/EMBEDDING.md).

</details>

## Özellikler

<table>
  <tr>
    <td width="50%"><img src="docs/images/language.webp" alt="Toplantıdaki dil menüsü"><br><b>Ne duyacağını seç.</b> Asıl ses arkada, istediğin kadar kısık kalır.</td>
    <td width="50%"><img src="docs/images/transcript.webp" alt="Toplantının yanındaki döküm"><br><b>Okuyarak takip et.</b> Altyazı ve dökümde hem çeviri hem asıl sözler var.</td>
  </tr>
  <tr>
    <td><img src="docs/images/chat.webp" alt="Çevrilen sohbet"><br><b>Her dilde yazış.</b> Herkes mesajı kendi dilinde görür.</td>
    <td><img src="docs/images/notes.webp" alt="Kararlar ve görevlerle toplantı notları"><br><b>Notlarla ayrıl.</b> Kararları ve görevleri içeren, kendi dilinde bir özet.</td>
  </tr>
</table>

| | |
| --- | --- |
| **Toplantıda** | Ekran paylaşımı, sohbet, el kaldırma ve animasyonlu tepkiler. Izgara ya da konuşmacı görünümü, tam ekran, tek dokunuşla büyüyen görüntüler. |
| **Görüntün** | Arka planını bulanıklaştır ya da arkana bir manzara veya kendi resmini koy. Bu iş senin cihazında yapılır, sunucu odanı hiç görmez. |
| **Dosyalar** | Sohbette resim ve belge. İçerikleri denetlenir, diske hiç yazılmaz. |
| **Senin sözcüklerin** | İsim ve terim listesi. Böylece tercüman ürün adlarını doğru söyler. |
| **Sen çalışırken** | Mini pencere konuşanı ya da paylaşılan ekranı gösterir. Bas-konuş ve diğer kısayollar için `?` tuşuna bas. |
| **Telefonda** | Ön ve arka kamera, ekrandaki toplantıya sokan QR kod, zayıf bağlantı için veri tasarrufu. |
| **Ses** | Gürültü süzme, mikrofonun kapalıyken konuşursan uyarı, her kişi için ayrı ses düzeyi. |
| **Gizlilik** | Bekleme odası, parola ve kilit. Sunucu sohbeti, dosyaları ve dökümü diske hiç yazmaz. |
| **Sonrası için** | Toplantı sahibi kaydı kendi bilgisayarına alır, kayıt sürerken bunu herkes görür. Dökümü, notları ve sohbeti herkes indirebilir ya da kendine mail attırabilir. |

<img src="docs/images/backgrounds.webp" alt="Dört kişilik bir toplantı: Maya'nın arkasında şehir ışıkları, Kenji'nin arkasında kuzey ışıkları var, Lucía bir stüdyoda, Deniz'in mutfağı bulanık. Sohbette bir resim ve bir PDF duruyor" width="100%">

**Odanı değil, kendini göster.** Arkandakini bulanıklaştır ya da sabit bir görsel, hareketli bir manzara veya kendi resmini seç. Resim ve belgeleri sohbete sürükleyip bırak.

<img src="docs/images/host.webp" alt="Toplantı sahibi Lucía'yı herkeste öne almış ve sessize alma, kamera kapatma ve çıkarma menüsünü açmış" width="100%">

**Düzen toplantı sahibinde.** Birini sessize alabilir, kamerasını ya da ekran paylaşımını kapatabilir, bir görüntüyü herkes için öne alabilir, konukların neleri kullanacağına karar verebilir, kişileri çıkarıp engelleyebilir ve yardımcı seçebilir. Kimse bir başkasının mikrofonunu ya da kamerasını açamaz, yalnızca açmasını isteyebilir.

<img src="docs/images/themes.webp" alt="Başlangıç sayfası altı temada: mavi, mor, yeşil, turuncu, pembe ve gri" width="100%">

**Altı tema, açık ve koyu.** Herkes kendi temasını seçer. Ziyaretçilerin ilk göreceği temayı `OTM_THEME` belirler.

## Nasıl çalışıyor

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/flow-dark.webp">
  <img src="docs/images/flow-light.webp" alt="Kenji Japonca konuşuyor. otm sunucusu sesini ve görüntüsünü iletiyor, her dil için bir tercüman kullanıyor. Maya İngilizce, Lucía İspanyolca, Deniz Türkçe duyuyor. Botlar MCP ya da WebSocket ile katılıyor. Çeviriyi Gemini, OpenAI ya da kendi modelin yapıyor." width="100%">
</picture>

Çeviri sunucuda yapılır. Bu yüzden İspanyolca dinleyen on kişi bir kişi kadar tutar, sessizlik ücretsizdir ve API anahtarın hiçbir tarayıcıya gitmez.

| | |
| --- | --- |
| İndirme boyutu | yaklaşık 21 MB, web uygulaması dahil |
| Boştayken bellek | 11 MB |
| Dört kameralı, dört dilli görüşmede bellek | 41 MB |
| Veritabanı, Redis ya da medya sunucusu gerekir mi | hayır |

<sub>1.0.0 sürümüyle, Linux x64 üzerinde kendi konteynerinde, tercümanın yerini tutan bir deneme programıyla ölçüldü.</sub>

## Yapay zekânı getir

<img src="docs/images/invite-ai.webp" alt="Toplantıya yapay zekâ davet etme penceresi" width="100%">

Yapay zekâlar da birer katılımcıdır: adları, sesleri vardır, el kaldırabilirler. Toplantı sahibi **Yapay zekâ davet et** bölümünü açar ve yalnızca o toplantıya ait bir anahtar alır:

```sh
claude mcp add --transport http meeting https://meet.example.com/mcp --header "Authorization: Bearer otm_..."
```

> *abc-defg-hij toplantısına Scribe adıyla katıl. Dinle, API'mizle ilgili soruları yanıtla, sonunda yapılacakları sohbete yaz.*

*"Kameraya bak"* ya da *"ekranıma bak"* dediğinde yapay zekâ tek bir fotoğraf ister. Bir kez ya da bu toplantı için izin verirsin, baktığını herkes görür, görüntünün kendisini hiçbir zaman almaz. Ayrıntılar: [Looking](docs/BOTS.md#looking-at-a-camera-or-a-screen).

MCP destekleyen her istemci çalışır. Sesli botlar WebRTC olmadan, [ham ses taşıyan bir WebSocket](docs/BOTS.md#websocket-for-voice-bots) ile de katılabilir.

## Başka model kullan

| | Sözlü çeviri | Sohbet ve notlar |
| --- | --- | --- |
| **Gemini** | `gemini-4-live-translate` | `gemini-3.5-flash-lite` |
| **OpenAI** | `gpt-realtime-translate` | `gpt-6-luna` |
| **Ollama, Groq, OpenRouter, vLLM…** | | OpenAI uyumlu API'si olan her model |
| **Geri kalan her şey** | istediğin dilde [küçük bir bağdaştırıcı](examples/speech_adapter.py) | |

Model adları birer ayardır, yeni model çıkınca yeni sürüm beklemezsin. Birkaç tane yazarsan birbirinin yerine geçerler. Maliyetler, birden fazla anahtar ve bağdaştırıcı protokolü: [Providers](docs/PROVIDERS.md).

## Bilmende fayda var

- Ses ve görüntü yolda şifrelidir ama uçtan uca değil. Çeviri için sunucunun konuşmayı duyması gerekir. Bkz. [Security](SECURITY.md).
- Sunucu hiçbir şey kaydetmez. Sohbet, dosyalar ve döküm bellekte durur, toplantıyla birlikte silinir. Toplantı sahibi kendi tarayıcısında kayıt alabilir; kayıt sürerken bunu herkes görür. Sunucuda bir mail hesabı ayarlıysa herkes yazılanları kendine gönderebilir.
- Bir sunucu birçok toplantı taşır ama bir toplantı tek sunucuda kalır. Odalar varsayılan olarak 50 kişiliktir.
- Engelleme tarayıcıya göre çalışır, gizli pencere bunu aşar. Önemli toplantılarda bekleme odasını aç.
- Chrome, Edge, Firefox ve Safari'nin güncel sürümleri için yapıldı. Her değişiklik Chromium ve Firefox'ta gerçek görüşmelerle test edilir.

## Belgeler

Belgeler İngilizcedir: [Ayarlar](docs/CONFIGURATION.md) · [Kurulum](docs/DEPLOYMENT.md) · [Sağlayıcılar](docs/PROVIDERS.md) · [Botlar ve yapay zekâ](docs/BOTS.md) · [Siteye gömme](docs/EMBEDDING.md) · [Değişiklikler](CHANGELOG.md)

## Katkı

`cargo run` bir sunucu başlatır, bunun için anahtar gerekmez. Yol haritası [CONTRIBUTING.md](CONTRIBUTING.md) dosyasında. Arayüzü bir dile çevirmek iyi bir başlangıçtır: [tek dosya](web/src/locales/en.ts).

## Lisans

[Apache 2.0](LICENSE), kişisel ve ticari kullanım için. [str0m](https://github.com/algesten/str0m), [axum](https://github.com/tokio-rs/axum), [rmcp](https://github.com/modelcontextprotocol/rust-sdk), [Svelte](https://svelte.dev) ve [lottie-web](https://github.com/airbnb/lottie-web) ile yapıldı.

Animasyonlu emojiler Google'ın [Noto Animated Emoji](https://googlefonts.github.io/noto-emoji-animation/) setinden, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) lisansıyla. Resimlerdeki insanlar gerçek değil, bir görsel modeliyle üretildi.

<p align="center">
  <br>
  <sub>Yapan: <a href="https://github.com/emreocell">Emre Öcel</a> · <a href="https://emreocel.com">emreocel.com</a></sub>
</p>
