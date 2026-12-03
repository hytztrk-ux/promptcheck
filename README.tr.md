<p align="center">
  <img src="assets/banner.svg" alt="promptcheck: prompt'lar için bir test çalıştırıcı" width="820">
</p>

<p align="center">
  Prompt'lar için bir test çalıştırıcı: prompt'ları ve beklediğiniz yanıtları bir TOML dosyasına yazın, bir ya da birkaç modelde çalıştırın, neyin bozulduğunu görün.
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/promptcheck/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/promptcheck/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/lisans-MIT-blue.svg" alt="Lisans: MIT"></a>
  <img src="https://img.shields.io/badge/rust-1.88%2B-orange.svg" alt="Rust 1.88+">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Platformlar: Linux, macOS, Windows">
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Türkçe</b> · <a href="README.zh-CN.md">简体中文</a>
</p>

---

Prompt'lar kimsenin test etmediği koddur. Bir sistem prompt'unu biraz
değiştirirsiniz ya da daha ucuz bir modele geçersiniz, bir hafta sonra JSON
çıktısının artık geçerli olmadığını veya yanıtın iade politikasını unuttuğunu
fark edersiniz. promptcheck prompt'ları ve beklenen yanıtları kodunuzun
yanında, tek bir TOML dosyasında tutar. `promptcheck run` bunları listelediğiniz
modellere gönderir (Ollama gibi yerel sunucular dahil OpenAI uyumlu her uç
nokta, ayrıca Anthropic ve Gemini), her yanıtı kontrol eder ve bir şey
bozulduysa sıfırdan farklı bir kodla çıkar; bu yüzden kendi bilgisayarınızda
da CI'da da aynı şekilde çalışır. Tek bir programdır: kurulacak bir çalışma
ortamı, hesap ya da telemetri yoktur.

<p align="center">
  <img src="assets/run-tr.svg" alt="promptcheck run --lang tr çıktısı: iki modelde üç testin sekiz sonucu, beklenen/gelen farkı ve JSON şema ihlali içeren iki başarısız sonuç, ardından model karşılaştırması ve özet" width="760">
</p>

<p align="center"><sub>Release derlemesinin gerçek çıktısı (bu çalıştırmada yanıtlar önbellekten geldi).
Buradaki iki "model", OpenAI uyumlu ve Anthropic API biçiminde yanıt veren yerel bir sahte (mock)
sunucudur; yanıtlar, süreler ve token sayıları gerçek modellerden değil, bu sunucudan gelir. Fiyatlar
örnek için uydurulmuştur. İngilizce çıktı <a href="README.md">İngilizce README</a>'de.</sub></p>

## Hızlı başlangıç

Bugün için kurulum yolu kaynak koddan derlemektir (Rust 1.88 veya üstü).
Linux, macOS ve Windows için hazır derlenmiş dosyalar [Releases sayfasında](https://github.com/hytztrk-ux/promptcheck/releases).

```sh
cargo install --git https://github.com/hytztrk-ux/promptcheck --locked

promptcheck init     # açıklamalı bir promptcheck.toml yazar
$EDITOR promptcheck.toml
promptcheck check    # dosyayı doğrular, hiçbir modeli çağırmaz
promptcheck run      # testleri çalıştırır, biri kalırsa çıkış kodu 1
```

Küçük bir test dosyası:

```toml
language = "tr"

[[provider]]
name = "yerel"
type = "openai"                          # OpenAI uyumlu her uç nokta
base_url = "http://localhost:11434/v1"   # burada: yerel bir Ollama sunucusu

[[provider]]
name = "bulut"
type = "anthropic"                       # ya da "gemini"
api_key = "${ANTHROPIC_API_KEY}"         # anahtarlar ortam değişkenlerinden gelir

[[model]]
name = "yerel"
provider = "yerel"
model = "yerel-model-adiniz"             # yer tutucu: sunucunuzun listelediği bir kimlik yazın

[[model]]
name = "bulut"
provider = "bulut"
model = "bulut-model-adiniz"             # yer tutucu

[[test]]
name = "baskent"
prompt = "{{ulke}} ülkesinin başkenti neresidir? Yalnızca şehrin adını yaz."
cases = [
  { ulke = "Fransa", baskent = "Paris" },
  { ulke = "Türkiye", baskent = "Ankara" },
]

[[test.assert]]
type = "equals"
value = "{{baskent}}"
ignore_case = true

[[test]]
name = "siparis-cikar"
system = "Siparişi JSON olarak çıkar: customer, items (name, quantity). Yalnızca JSON."
prompt = "Merhaba, ben Deniz. Bana 2 paket Türk kahvesi gönderir misiniz?"

[[test.assert]]
type = "json_path"
path = "$.items[0].quantity"
equals = 2
```

Kendi `models` listesi olmayan her test, her modelde çalışır ve rapor
modelleri yan yana karşılaştırır.

## Neler yapar

- **Sağlayıcılar:** OpenAI uyumlu her sohbet uç noktası (bulut API'leri,
  ağ geçitleri, Ollama, llama.cpp sunucusu, LM Studio), Anthropic Messages API
  ve Gemini API. Ağ geçitleri için özel başlıklar. Anahtarlar `${ORTAM_DEGISKENI}`
  başvurularından gelir, hiçbir zaman yazdırılmaz ve bir API anahtarı hata
  mesajında geri gönderse bile mesajdan silinir.
- **Testler:** bir sistem prompt'u ve bir kullanıcı prompt'u ya da tam bir
  mesaj listesi; bir testi birden çok girdiyle çalıştırmak için `cases` ve
  `matrix` ile `{{değişkenler}}`; test başına model listesi, sıcaklık (temperature),
  çıktı sınırı ve zaman aşımı.
- **Kontroller (assertion):** `contains` (hepsi ya da herhangi biri, isteğe
  bağlı büyük/küçük harf duyarsız), `not_contains`, `equals`, `regex`,
  `starts_with`, `ends_with`, karakter ya da kelime cinsinden `length`,
  `is_json`, `json_schema` (belgelenmiş bir alt küme), beklenen değerle
  `json_path`, `latency`, sağlayıcı kullanım bilgisi verdiğinde `tokens` ve
  `cost`, ve `snapshot`.
- **Hakem (judge):** başka bir tanımlı modelin yanıtı bir ölçüte (rubric) göre
  değerlendirdiği isteğe bağlı bir kontrol. Kararı çalıştırmadan çalıştırmaya
  değişebildiği için göründüğü her yerde deterministik olmadığı belirtilir.
- **Kararsız çıktılar:** `--repeat 5 --pass-rate 0.8` her testi beş kez
  çalıştırır, dördü geçerse testi geçmiş sayar.
- **Raporlar:** her kontrolün ayrıntısını ve beklenen/gelen satır farkını
  gösteren bir terminal tablosu, model karşılaştırması (geçen sayısı, süre,
  token, girdiğiniz fiyatlarla maliyet), `--format json`, CI için JUnit XML ve
  pull request'ler ya da iş özetleri için Markdown raporu.
- **Önbellek:** yanıtlar sağlayıcı, uç nokta, model ve isteğin tam gövdesine
  göre önbelleğe alınır; değişmeyen testler tekrar token harcamaz.
  `--no-cache` önbelleği atlar.
- **Anlık görüntüler (snapshot):** `--update-snapshots` yanıtları commit
  edeceğiniz düz metin dosyalarına kaydeder; sonraki çalıştırmalar bir yanıt
  değiştiğinde farkı gösterir.
- **Çalıştırma denetimi:** eşzamanlılık sınırı, `--filter`, `--tag`, `--model`,
  `--fail-fast`, 429 / 5xx / zaman aşımlarında `Retry-After` başlığına uyan
  geri çekilmeli yeniden deneme.
- İngilizce ve Türkçe çıktı (`--lang tr` ya da `LANG` değişkeninden), ve
  belgelenmiş çıkış kodları:

| Kod | Anlamı |
|---|---|
| `0` | Seçilen tüm testler geçti. |
| `1` | En az bir test kaldı. |
| `2` | Geçersiz test dosyası ya da komut satırı, tanımsız `${DEĞİŞKEN}` veya filtreyle eşleşen test yok. |
| `3` | Kalan test yok, ama bazı istekler tamamlanamadı (ağ, zaman aşımı, HTTP hatası). |

`promptcheck check` hiçbir şey göndermeden dosyayı doğrular; tanımsız bir
anahtar değişkeni orada yalnızca uyarıdır, böylece gizli bilgilere erişimi
olmayan CI işleri de dosyayı denetleyebilir. `promptcheck list` testleri ve
bir çalıştırmanın kaç çağrı yapacağını gösterir.

## Nasıl çalışır

```mermaid
flowchart LR
    file[promptcheck.toml] --> plan[Plan<br/>test x durum x model x tekrar]
    plan --> cache{Önbellekte var mı?}
    cache -->|evet| check
    cache -->|hayır| api[OpenAI uyumlu /<br/>Anthropic / Gemini API<br/>zaman aşımı, yeniden deneme]
    api --> store[(.promptcheck/cache)]
    api --> check[Kontroller<br/>metin, JSON, süre, kullanım]
    check -->|judge| judge[Hakem model]
    check -->|snapshot| snaps[(.promptcheck/snapshots)]
    check --> report[Tablo / JSON / JUnit / Markdown<br/>çıkış kodu]
```

Test, değişken durumu, model ve tekrarın her birleşimi bir istektir. İstekler
sınıra kadar eşzamanlı çalışır; her yanıt gelir gelmez kontrol edilir.
Önbellek anahtarı; sağlayıcı türü, temel URL, model kimliği, tam JSON gövdesi
ve tekrar sırasının SHA-256 özetidir. Anahtarlar ve başlıklar bunun parçası
değildir ve hiçbir zaman diske yazılmaz.

## Diğer seçeneklerle karşılaştırma

| | promptcheck | Bir API'ye karşı elle yazılmış betikler | Bulut tabanlı değerlendirme platformu | Bir betik dilinde değerlendirme kütüphanesi |
|---|---|---|---|---|
| Testler nerede durur | Deponuzdaki tek bir TOML dosyasında | Dağınık kodda | Sağlayıcının web uygulamasında ya da veritabanında | Deponuzdaki kod ve yapılandırmada |
| Ne kurulur | Tek bir program | Bir dil ortamı ve SDK'lar | Yerelde hiçbir şey; bir hesap | Bir çalışma ortamı ve paketleri |
| CI ile kullanım | Çıkış kodları, JUnit, Markdown | Ne yazarsanız | Genellikle bir API ya da eklenti | Genellikle iyi |
| Kontroller | Sabit bir küme: metin, JSON, süre, kullanım, hakem, anlık görüntü | Kodladığınız her şey | Genellikle geniş; panolar ve veri kümeleriyle | Genellikle geniş ve kodla genişletilebilir |
| Veri makinenizden çıkar mı | Yalnızca tanımladığınız model API'lerine | Aynı | Ayrıca platforma | promptcheck ile aynı |

promptcheck bilerek küçük tutuldu. Özel puanlama kodu, büyük veri kümeleri,
insan değerlendirme kuyrukları ya da zaman içindeki panolar gerekiyorsa bir
kütüphane veya platform daha uygundur. promptcheck, değiştirirken bir grup
prompt'u dürüst tutmak içindir.

## Ölçülen değerler

Bu derlemede, derlendiği makinede ölçüldü (Linux x86_64, glibc, başka
derlemelerle paylaşılan 2 çekirdek). Bunlar ölçümdür, garanti değildir.

| | |
|---|---|
| Release dosyası (`target/release/promptcheck`, strip edilmiş) | 4,2 MiB (4 436 504 bayt) |
| Yapay gecikmesi olmayan yerel bir sahte sunucuya 200 istek (100 durum × 2 model, eşzamanlılık 8) | Üç çalıştırmada 1,03 – 1,08 sn, en yüksek RSS (`VmHWM`) 7,1 – 7,4 MiB, 3 iş parçacığı |
| Aynı 200 test yeniden, tüm yanıtlar önbellekten | 5 – 9 ms |

Sahte sunucu bir Python HTTP sunucusudur ve önbelleksiz ölçümde büyük
olasılıkla darboğaz odur; bu sayıyı promptcheck'in kendi işi için bir üst
sınır olarak okuyun. Gerçek modellerde süre, modelin
harcadığı süredir; promptcheck'in istek başına eklediği bunun yanında
küçüktür. Bellek, çalışma sürerken `/proc/<pid>/status` dosyasından okundu.

## Belgeler

Tam başvuru belgesi [docs/reference.tr.md](docs/reference.tr.md) dosyasında:
her komut ve seçenek, test dosyasının her anahtarı, her kontrol türü, JSON
Schema alt kümesi, hakem, önbellek ve anlık görüntülerin nasıl çalıştığı,
rapor biçimleri ve bir GitHub Actions örneği. Açıklamalı bir örnek
[`promptcheck.example.toml`](promptcheck.example.toml) dosyasında;
`promptcheck init` aynı dosyayı yazar.

## Sınırlamalar

promptcheck 0.1'in yapmadığı ya da sınırlı yaptığı şeyler:

- **Gerçek sağlayıcı API'leri yalnızca yerel sahte sunuculara karşı
  denendi.** Test takımı ve ekran görüntüleri; OpenAI uyumlu, Anthropic ve
  Gemini istek ve yanıt biçimlerini, hata gövdelerini, 401'i, yeniden
  denemeli 429'u, zaman aşımlarını ve bozuk yanıtları taklit eden sahte
  sunucular kullanır. Bu sürüm hazırlanırken gerçek bir bulut API'sine ya da
  gerçek bir yerel model sunucusuna istek gönderilmedi. API biçimleri
  değişir; bir sağlayıcı biçimini değiştirirse promptcheck'in güncellenmesi
  gerekebilir.
- **Akış (streaming), araçlar, görseller ve yapılandırılmış çıktı modları
  yok.** promptcheck düz metin sohbet istekleri gönderir ve yanıtın metnini
  okur. JSON modu, fonksiyon çağırma ya da görsel girdi gibi sağlayıcı
  özellikleri sunulmaz; sağlayıcıya özel ayarlar yalnızca `headers` ve
  `max_tokens_field`.
- **Model adlarını siz verirsiniz.** promptcheck'te model ya da fiyat listesi
  yoktur. Örneklerde bilerek yer tutucular kullanıldı.
- **Hakem bir modeldir.** Kararı çalıştırmadan çalıştırmaya değişebilir ve
  ancak hakem model ve ölçüt kadar iyidir. Deterministik olmadığı belirtilir,
  ama yine de geçme/kalma sonucuna sayılır.
- **Anlık görüntüler tekrarlanabilir yanıtlar varsayar.** Sıcaklık 0 olsa bile
  sağlayıcılar birebir aynı çıktıyı garanti etmez; arada değişiklik bekleyin.
- **Önbelleğin süresi dolmaz** ve her istek ve tekrar sırası için tek bir
  örnek tutar. Taze yanıt istediğinizde `.promptcheck/cache` klasörünü silin
  ya da `--no-cache` kullanın.
- **Token sayıları ve maliyetler, sağlayıcının bildirdiği kullanımdan** ve
  sizin girdiğiniz fiyatlardan gelir. Sunucu kullanım bildirmezse `tokens` ve
  `cost` kontrolleri kalmış sayılmaz, atlanır (JSON raporunda görünür).
- **JSON Schema bir alt kümedir** (`$ref`, `oneOf`, `anyOf`, `allOf`, `format`
  yok). Desteklenmeyen anahtar kelimeler yok sayılmaz, dosya yüklenirken
  reddedilir.
- **`ignore_case`, dile özgü kurallar olmadan Unicode küçük harfe çevirme
  kullanır**; bu yüzden Türkçedeki `İ`/`i` ve `I`/`ı` çiftleri aynı harf
  sayılmaz.
- Türkçe modda bazı metinler İngilizce kalır: `--help`, test dosyasının
  doğrulama hataları, kontrol etiketleri (test dosyasının sözdizimini
  kullanırlar), JSON Schema ihlal ayrıntıları ve istek hata mesajları.
- Yalnızca burada derleyen Rust sürümüyle (1.97) denendi; 1.88 alt sınırı
  `rust-version` ayarından ve bağımlılıkların bildirdiği alt sınırlardan
  gelir, 1.88 araç zinciriyle derlenmedi.

## Yol haritası

Fikirler, söz değil:

- İki JSON raporunu (bir prompt değişikliğinin öncesi ve sonrası)
  karşılaştıran bir `promptcheck diff`.
- Prompt'ları ayrı dosyalardan okuma (`prompt_file = "prompts/destek.md"`).
- Önbellek için süre sınırı ve bir `cache prune` komutu.
- Gömme (embedding) tabanlı, belirsiz olduğu açıkça belirtilen bir
  `similar_to` kontrolü.
- İlk token'a kadar geçen süreyi ölçmek için akışlı istekler.
- OpenAI uyumlu biçimin uymadığı yerlerde başka sağlayıcı biçimleri.

## Katkıda bulunma

Hata bildirimleri ve pull request'ler Türkçe ya da İngilizce olarak memnuniyetle
karşılanır. Bkz. [CONTRIBUTING.md](CONTRIBUTING.md).

## Lisans

[MIT](LICENSE) © The promptcheck contributors

---

<p align="center"><sub><a href="https://nexnexus.com">NEXNEXUS</a> bünyesinde geliştirilip sürdürülüyor.</sub></p>
