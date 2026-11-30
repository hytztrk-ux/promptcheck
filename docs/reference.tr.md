# promptcheck başvuru belgesi

[English](reference.md) | **Türkçe** · [README'ye dön](../README.tr.md)

- [Komutlar](#komutlar)
- [Çıkış kodları](#çıkış-kodları)
- [Test dosyası başvurusu](#test-dosyası-başvurusu)
- [Kontroller](#kontroller)
- [Tekrarlar ve kararsız çıktılar](#tekrarlar-ve-kararsız-çıktılar)
- [Önbellek](#önbellek)
- [Anlık görüntüler](#anlık-görüntüler)
- [Raporlar](#raporlar)
- [CI'da çalıştırma](#cida-çalıştırma)

## Komutlar

| Komut | Ne yapar |
|---|---|
| `promptcheck init [--force]` | Açıklamalı bir örnek test dosyasını `promptcheck.toml` dosyasına (ya da `--config` ile verilen yola) yazar. |
| `promptcheck check` | Test dosyasını doğrular ve tam bir çalıştırmanın kaç model çağrısı yapacağını yazar. Hiçbir şey göndermez. |
| `promptcheck list` | Testleri etiketleri, modelleri, değişken birleşimi sayısı ve kontrol türleriyle listeler. Hiçbir şey göndermez. |
| `promptcheck run [seçenekler]` | Testleri çalıştırır ve bir rapor yazar. |

Genel seçenekler:

| Seçenek | Açıklama |
|---|---|
| `-c, --config <YOL>` | Test dosyası. Varsayılan `promptcheck.toml` ya da `PROMPTCHECK_CONFIG` ortam değişkeni. |
| `--lang en\|tr` | Çıktı dili. Varsayılan: test dosyasındaki `language`, sonra `LC_ALL`, `LC_MESSAGES`, `LANG` (tanımlı olan ilki `tr` ile başlıyorsa Türkçe), sonra İngilizce. `PROMPTCHECK_LANG` de çalışır. |
| `--color auto\|always\|never` | Terminal raporunda renkler. `auto`, stdout bir terminalse ve `NO_COLOR` tanımlı değilse renk kullanır. |

`run` seçenekleri:

| Seçenek | Açıklama |
|---|---|
| `-f, --filter <METİN>` | Yalnızca adında `METİN` geçen testler (büyük/küçük harf duyarsız). Tekrarlanabilir; herhangi bir filtre eşleşirse test çalışır. |
| `-t, --tag <ETİKET>` | Yalnızca bu etikete sahip testler. Tekrarlanabilir; herhangi bir etiket yeter. |
| `-m, --model <AD>` | Yalnızca bu model takma adları. Tekrarlanabilir. |
| `-j, --concurrency <N>` | Aynı anda yürüyen istek sayısı, 1 ile 64 arası. Varsayılan: `[defaults]` içindeki `concurrency`, yoksa 4. |
| `--repeat <N>` | Seçilen her testi N kez çalıştırır (1 ile 100 arası). Dosyadaki `repeat` değerini geçersiz kılar. |
| `--pass-rate <ORAN>` | Geçmesi gereken tekrar oranı; 0'dan büyük, en fazla 1. Dosyadaki `pass_rate` değerini geçersiz kılar. |
| `--fail-fast` | Artık geçemeyecek ilk testten sonra yeni istek başlatmaz. Yürümekte olan istekler tamamlanır. Atlanan birleşimler "çalıştırılmadı" olarak raporlanır. |
| `--no-cache` | Yanıt önbelleğini ne okur ne yazar. |
| `--update-snapshots` | Karşılaştırmak yerine güncel yanıtları yeni anlık görüntüler olarak kaydeder. |
| `--format table\|json\|junit\|markdown` | stdout'a ne yazılacağı. Varsayılan `table`. |
| `--json <YOL>`, `--junit <YOL>`, `--markdown <YOL>` | O raporu ayrıca bir dosyaya yazar. Birlikte kullanılabilir; örneğin ekranda tablo, CI için JUnit. |

Uyarılar (örneğin `check` sırasında tanımsız bir değişken) stderr'e gider;
böylece stdout'taki `--format json` çıktısı geçerli JSON olarak kalır.

## Çıkış kodları

| Kod | Anlamı |
|---|---|
| `0` | Seçilen tüm testler geçti. |
| `1` | En az bir test bir kontrolden kaldı. |
| `2` | Test dosyası geçersiz, bir komut satırı seçeneği hatalı, `run` sırasında bir `${DEĞİŞKEN}` tanımsız ya da filtrelerle eşleşen test yok. |
| `3` | Kalan test yok, ama en az bir istek, ayarlanan yeniden denemelerden sonra da tamamlanamadı (ağ hatası, zaman aşımı, HTTP hatası, okunamayan yanıt). |

Hem kalan test hem istek hatası varsa kod `1` olur.

## Test dosyası başvurusu

Eksiksiz, açıklamalı bir örnek
[`promptcheck.example.toml`](../promptcheck.example.toml) dosyasında;
`promptcheck init` aynı dosyayı yazar. Bilinmeyen anahtarlar reddedilir, böylece
yazım hataları erken yakalanır; tüm sorunlar tek seferde raporlanır.

Süreler `"500ms"`, `"30s"`, `"2m"` ya da `"1m 30s"` gibi metinlerdir. Düz bir
sayı saniye demektir.

### Ortam değişkenleri

Her metin değeri `${AD}` içerebilir; bu, `AD` ortam değişkeninin değeriyle
değiştirilir. `${AD:-varsayılan}`, `AD` tanımsız ya da boşsa `varsayılan`
değerini kullanır; `$${` düz bir `${` verir. Değiştirme yalnızca değerlerde
yapılır, yorumlarda asla.

`run` sırasında tanımsız bir değişken, adını belirten bir hatadır. `check` ve
`list` hiçbir istek göndermediği için yalnızca uyarır ve devam eder; böylece
CI, anahtarı olmayan işlerde de dosyayı doğrulayabilir.

`${...}` (ortam) ve `{{...}}` (test değişkenleri) farklı şeylerdir: ilki
dosya yüklenirken bir kez, ikincisi her durum için ayrı çözülür.

### En üst düzey

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `language` | – | `"en"` ya da `"tr"`. `--lang` verilmediğinde çıktı dili. |

### `[defaults]`

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `temperature` | gönderilmez | Örnekleme sıcaklığı, 0 ile 2 arası. Tanımlı değilse alan gönderilmez ve sağlayıcının varsayılanı geçerli olur. |
| `max_tokens` | `512` | Yanıt başına çıktı sınırı. |
| `timeout` | `"60s"` | Her HTTP denemesi için. |
| `retries` | `2` | Yeniden denenebilir bir hatadan sonraki ek deneme sayısı (0 ile 10 arası). |
| `retry_delay` | `"1s"` | İlk yeniden denemeden önceki bekleme; her seferinde iki katına çıkar, en fazla 30 sn. Saniye cinsinden bir `Retry-After` başlığı önceliklidir. |
| `concurrency` | `4` | Aynı anda yürüyen istek sayısı (1 ile 64 arası). |
| `models` | tüm modeller | Kendi listesi olmayan testlerin çalışacağı model takma adları. |
| `judge` | – | Model belirtmeyen `judge` kontrollerinin kullandığı model takma adı. |
| `repeat` | `1` | Test ve model başına çalıştırma sayısı (1 ile 100 arası). |
| `pass_rate` | `1.0` | Geçmesi gereken tekrar oranı. |

Yeniden denenen hatalar: HTTP 408, 409, 429 ve 5xx, zaman aşımları ve
bağlantı hataları. Diğer 4xx yanıtları (401, 403, 400, 404 ...) ve okunamayan
gövdeler hemen başarısız olur, çünkü yeniden denemek onları değiştirmez.

### `[storage]`

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `cache_dir` | `".promptcheck/cache"` | Yanıt önbelleği. Git dışında tutun. |
| `snapshot_dir` | `".promptcheck/snapshots"` | Kaydedilmiş yanıtlar. Bunları commit edin. |

Göreli yollar test dosyasının bulunduğu klasöre göre çözülür.

### `[[provider]]`

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `name` | zorunlu | Modeller bu adla başvurur. |
| `type` | zorunlu | `"openai"` (OpenAI uyumlu her sohbet uç noktası; `"openai-compatible"` da kabul edilir), `"anthropic"` ya da `"gemini"`. |
| `base_url` | türe göre | Aşağıya bakın. Sondaki `/` yok sayılır. |
| `api_key` | – | `${ORTAM_DEGISKENI}` kullanın. Yerel sunucular için isteğe bağlı. |
| `headers` | – | Ek istek başlıkları, örneğin bir ağ geçidi için: `headers = { "x-team" = "${TEAM_TOKEN}" }`. Yerleşik bir başlıkla aynı ada sahip başlık onun yerine geçer. Değerler gizli bilgi olarak ele alınır. |
| `max_tokens_field` | `"max_tokens"` | Yalnızca `openai`: bu alan adını bekleyen sunucular için `"max_completion_tokens"` yapın. |
| `anthropic_version` | `"2023-06-01"` | Yalnızca `anthropic`: `anthropic-version` başlığının değeri. |

Her türün gönderdiği:

| `type` | İstek | Anahtar başlığı | Varsayılan `base_url` |
|---|---|---|---|
| `openai` | `POST {base_url}/chat/completions` | `Authorization: Bearer <anahtar>` | `https://api.openai.com/v1` |
| `anthropic` | `POST {base_url}/v1/messages` (`base_url` `/v1` ile bitiyorsa `{base_url}/messages`) | `x-api-key: <anahtar>` | `https://api.anthropic.com` |
| `gemini` | `POST {base_url}/v1beta/models/{model}:generateContent` (`base_url` zaten `/v1beta` ya da `/v1` ile bitiyorsa ek sürüm parçası eklenmez) | `x-goog-api-key: <anahtar>` | `https://generativelanguage.googleapis.com` |

Gemini anahtarı URL'de değil başlıkta gider; bu yüzden bir hata mesajında
görünemez.

OpenAI uyumlu biçimi konuşan yerel sunucular `type = "openai"` ile çalışır.
Tipik temel URL'ler (bunlar sunucuların olağan varsayılanlarıdır; kendi
sunucunuzu kontrol edin):

```toml
base_url = "http://localhost:11434/v1"   # Ollama
base_url = "http://localhost:8080/v1"    # llama.cpp sunucusu
base_url = "http://localhost:1234/v1"    # LM Studio
```

### `[[model]]`

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `name` | zorunlu | Testlerde, raporlarda ve anlık görüntü dosya adlarında kullanılan takma ad. |
| `provider` | zorunlu | Bir `[[provider]]` adı. |
| `model` | zorunlu | Sağlayıcının beklediği model kimliği. promptcheck hangi kimliklerin var olduğunu bilmez; sağlayıcınızın listelediklerini kullanın. |
| `temperature`, `max_tokens`, `timeout` | `[defaults]` değerleri | Model başına geçersiz kılma. |
| `price` | – | `{ input = 0.15, output = 0.60 }`: girdiğiniz şekliyle, milyon girdi ve çıktı tokenı başına ABD doları. `cost` kontrolleri için gerekir ve model karşılaştırmasında gösterilir. promptcheck'in kendi fiyat listesi yoktur. |

`temperature`, `max_tokens` ve `timeout` için öncelik: test, sonra model,
sonra `[defaults]`.

### `[[test]]`

| Anahtar | Varsayılan | Açıklama |
|---|---|---|
| `name` | zorunlu | Benzersiz. `--filter`, raporlar ve anlık görüntü yolları için kullanılır. |
| `description` | – | Serbest metin. |
| `tags` | `[]` | `--tag` için. |
| `models` | `[defaults].models` | Çalıştırılacak model takma adları. Birden fazlaysa rapor onları karşılaştırır. |
| `system` | – | Sistem prompt'u. |
| `prompt` | – | Kullanıcı mesajı. `prompt` ya da `messages` zorunludur. |
| `messages` | – | Tam konuşma: `[{ role = "system"\|"user"\|"assistant", content = "..." }, ...]`. En az bir kullanıcı mesajı gerekir. |
| `vars` | `{}` | Tüm durumların paylaştığı değişkenler. |
| `cases` | – | Değişken tablolarından oluşan liste; her biri bir durum. |
| `matrix` | – | Listelerden oluşan tablo; her birleşim bir durumdur. `cases` ile birlikte kullanılırsa her durum her birleşimle çaprazlanır. |
| `assert` | zorunlu | Bir ya da daha fazla kontrol (`[[test.assert]]`). |
| `repeat`, `pass_rate` | `[defaults]` değerleri | Bkz. [Tekrarlar](#tekrarlar-ve-kararsız-çıktılar). |
| `temperature`, `max_tokens`, `timeout` | modelin değerleri | Test başına geçersiz kılma. |

#### Değişkenler

`system`, `prompt`, `messages` içindeki ve `contains`, `not_contains`,
`equals`, `regex`, `starts_with`, `ends_with` kontrollerinin metin
değerleriyle `judge` ölçütlerindeki `{{ad}}`, her durum için değiştirilir.
Yalnızca `{{` + bir ad (harf, rakam, `_`, `-`; çevresinde boşluk olabilir) +
`}}` bir yer tutucudur; bu yüzden prompt içindeki JSON örneklerine
dokunulmaz. Bir durumda değeri olmayan yer tutucu bir doğrulama hatasıdır.
Değerler metin, sayı ya da mantıksal değer olabilir.

```toml
[[test]]
name = "baskent"
prompt = "{{ulke}} ülkesinin başkenti neresidir? Yalnızca şehrin adını yaz."
cases = [
  { ulke = "Fransa", baskent = "Paris" },
  { ulke = "Japonya", baskent = "Tokyo" },
]
[[test.assert]]
type = "equals"
value = "{{baskent}}"
ignore_case = true
```

```toml
[[test]]
name = "selamlama"
prompt = "{{kitle}} bir müşteriyi {{dil}} selamla."
vars = { dukkan = "Kahve Dünyası" }
matrix = { dil = ["İngilizce", "Türkçe"], kitle = ["yeni", "düzenli"] }   # 4 durum
```

Bir testin en fazla 256 durumu olabilir. Raporlarda bir durum, prompt'un
kullandığı değişkenlerle etiketlenir (`baskent [ulke=Fransa]`); bu benzersiz
değilse değişen tüm değişkenler gösterilir.

## Kontroller

Her `[[test.assert]]` bir `type` taşır. Hepsi her yanıtta çalışır; hiçbiri
kalmazsa test geçer. Bir kontrol *atlanabilir* de (örneğin sağlayıcı kullanım
bildirmediğinde `tokens`); atlama testi kaldırmaz ve JSON raporunda görünür.

| `type` | Anahtarlar | Ne zaman geçer |
|---|---|---|
| `contains` | `value` ya da `values`, `any` (false), `ignore_case` (false) | Yanıt tüm değerleri (ya da `any = true` ile herhangi birini) içeriyorsa. |
| `not_contains` | `value` ya da `values`, `ignore_case` | Yanıt değerlerin hiçbirini içermiyorsa. |
| `equals` | `value`, `ignore_case` (false), `trim` (true) | Yanıt değere eşitse; `trim` ile iki taraftaki baş ve sondaki boşluklar yok sayılır. Başarısızlıkta satır farkı gösterilir. |
| `regex` | `pattern`, `ignore_case` | Desen yanıtın herhangi bir yerinde eşleşiyorsa. Tam eşleşme için `^...$` kullanın. [Sözdizimi](https://docs.rs/regex/latest/regex/#syntax). |
| `starts_with` / `ends_with` | `value`, `ignore_case` | Yanıtın baştaki / sondaki boşlukları yok sayılır. |
| `length` | `min`, `max`, `unit` (`"chars"` ya da `"words"`) | (Kırpılmış yanıtın) karakter sayısı ya da boşlukla ayrılmış kelime sayısı sınırlar içindeyse. |
| `is_json` | – | Yanıt JSON olarak ayrıştırılabiliyorsa. |
| `json_schema` | `schema` | Yanıt JSON ise ve şemaya uyuyorsa (alt küme aşağıda). `schema` bir TOML tablosu ya da JSON içeren bir metindir. |
| `json_path` | `path`, `equals` (isteğe bağlı) | Yol varsa ve verildiyse değere eşitse. Sayılar değerle karşılaştırılır (`2`, `2.0`'a eşittir). |
| `latency` | `max` (süre) | Başarılı HTTP denemesi en fazla `max` sürdüyse. |
| `tokens` | `max` (toplam), `max_input`, `max_output` | Bildirilen kullanım sınırlar içindeyse. Sağlayıcı kullanım bildirmezse atlanır. |
| `cost` | `max` (ABD doları) | Kullanım × modelin `price` değeri en fazla `max` ise. Testin her modelinde `price` olmalıdır. Kullanım bildirilmezse atlanır. |
| `judge` | `rubric`, `model` (varsayılan `[defaults].judge`) | Başka bir model yanıtın ölçütü karşıladığını söylüyorsa. Deterministik değildir, aşağıya bakın. |
| `snapshot` | – | Yanıt kayıtlı anlık görüntüye eşitse. Bkz. [Anlık görüntüler](#anlık-görüntüler). |

Tüm JSON kontrollerinde, yanıtın çevresindeki tek bir Markdown kod çiti
(```` ```json ... ``` ````) ayrıştırmadan önce kaldırılır, çünkü modeller bunu
çok sık ekler. JSON'un çevresindeki başka herhangi bir şey onu geçersiz kılar.

`ignore_case`, dile özgü kurallar olmadan Unicode küçük harfe çevirme
kullanır. Özellikle Türkçedeki noktalı/noktasız i çiftleri (`İ`/`i`, `I`/`ı`)
aynı harf sayılmaz.

### JSON yolları

`$.items[0].name`, `items[0].name` (`$.` isteğe bağlıdır), `$["noktalı
anahtar"]` ve tüm belge için `$`. Joker karakter, filtre ya da dilim yoktur.

### JSON Schema alt kümesi

Desteklenen anahtar kelimeler: `type` (bir ad ya da liste), `properties`,
`required`, `additionalProperties` (mantıksal değer ya da şema), `items`,
`enum`, `const`, `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`,
`minLength`, `maxLength`, `pattern`, `minItems`, `maxItems`. `title`,
`description`, `examples`, `$schema` ve `$id` kabul edilir ve yok sayılır.

Diğer her anahtar kelime (`$ref`, `oneOf`, `anyOf`, `allOf`, `format`, ...)
dosya yüklenirken reddedilir; böylece bir şema göründüğünden daha azını
sessizce kontrol etmez. İhlaller yollarıyla birlikte raporlanır: toplam
sayı ve ilk beşi.

### Hakem (judge)

```toml
[defaults]
judge = "degerlendirici"     # [[model]] içinde tanımlı bir model takma adı

[[test.assert]]
type = "judge"
rubric = "Yanıt iade öneriyor ve 30 günlük iade politikasının ötesinde bir söz vermiyor."
# model = "baska-degerlendirici"   # kontrol başına
```

Hakem model sabit bir sistem prompt'u, testin son kullanıcı mesajını, yanıtı
ve ölçütü sıcaklık 0 ile alır ve `{"pass": true|false, "reason": "..."}`
biçiminde yanıt vermesi istenir. PASS ya da FAIL ile başlayan bir yanıt da
kabul edilir; başka her şey kontrolü okunamadı diye kaldırır. Hakem çağrısı
diğer çağrılarla aynı önbellekten, yeniden denemelerden ve zaman aşımından
geçer.

Karar bir modelden gelir; bu yüzden aynı yanıt için çalıştırmadan
çalıştırmaya değişebilir ve ancak hakem model ve ölçüt kadar iyidir.
Raporlar onu `judge (non-deterministic)` olarak işaretler, JSON'da
`"deterministic": false` bulunur ve bir hakem kullanıldıysa terminal özeti
bunu belirtir. İstediğinizi ifade edebiliyorlarsa deterministik kontrolleri
tercih edin. `latency` de deterministik olmayan olarak işaretlenir.

## Tekrarlar ve kararsız çıktılar

`--repeat 5 --pass-rate 0.8` ile her test ve model beş kez çalışır ve en az
dördü geçerse geçmiş sayılır (gereken sayı yukarı yuvarlanır). Çalıştırmalar
bağımsız isteklerdir; her tekrarın kendi önbellek kaydı vardır, bu yüzden
önbellekten yapılan bir yeniden çalıştırma aynı beş yanıtı yeni çağrı
yapmadan üretir.

Tabloda `5 çalıştırmanın 4 tanesi geçti, gereken 4` yazar; başarısızlık
ayrıntısı kalan ilk çalıştırmayı gösterir.

## Önbellek

Yanıtlar `cache_dir` içinde, istek başına bir JSON dosyası olarak saklanır.
Anahtar; sağlayıcı türü, `base_url`, model kimliği, isteğin tam gövdesi
(mesajlar, sıcaklık, çıktı sınırı) ve tekrar sırasının SHA-256 özetidir.
Anahtarlar ve başlıklar bunun parçası değildir ve saklanmaz. Dolayısıyla bir
prompt'u, bir değişkeni, modeli ya da bir parametreyi değiştirmek yeni bir
istek yapar; değişmemiş bir test bir sonraki çalıştırmada hiçbir şeye mal
olmaz.

Önbellekteki yanıtlar, alındıkları andaki süreyi saklar; önbellekten gelen
bir yanıttaki `latency` kontrolü bunu belirtir. Hata yanıtları hiçbir zaman
önbelleğe alınmaz.

Süre sınırı yoktur. Temizlemek için klasörü silin ya da `--no-cache`
kullanın. Sıcaklık 0'ın üzerindeyse önbellek tek bir örneği dondurur; bir
yanıtın gerçekte ne kadar kararlı olduğunu ölçmek için `--repeat` ile
`--no-cache` kullanın.

## Anlık görüntüler

`snapshot` kontrolü yanıtı daha önce kaydedilmiş bir dosyayla karşılaştırır:

```sh
promptcheck run --update-snapshots   # yanıtları kaydet (ya da yeniden kaydet)
promptcheck run                      # bir yanıt değişince kal
```

Dosyalar `snapshot_dir/<test>/<model>.txt`, birden çok durumu olan testlerde
`<model>--<durum kimliği>.txt` biçimindedir (kimlik, durumun değişkenlerinin
kısa bir özetidir). Adlar küçük harfe çevrilir ve `a-z`, `0-9`, `_`, `.` ve
`-` karakterlerine indirgenir. Satır sonları normalleştirilir ve sondaki
boşluklar yok sayılır. Dosyaları commit edin: incelemedeki fark, yanıtın nasıl
değiştiğini gösterir. Eksik bir anlık görüntü, `--update-snapshots`
çalıştırma ipucuyla kalır.

Anlık görüntüler en iyi, aynı istek için aynı şekilde yanıt veren bir modelle
sıcaklık 0'da çalışır; o durumda bile sağlayıcılar birebir aynı çıktıyı
garanti etmez.

## Raporlar

**Tablo** (varsayılan): her test, durum ve model için durum, ortalama süre,
ortalama toplam token ve bir not içeren bir satır; ardından her başarısızlığın
ayrıntısı (kontrol, neden kaldığı, ne geldiği ve `equals` ile `snapshot` için
satır farkı); birden fazla model çalıştıysa model karşılaştırması; bir özet.

**JSON** (`--format json`): anahtarlar her zaman İngilizcedir. Kısaltılmış bir
örnek:

```json
{
  "tool": "promptcheck",
  "version": "0.1.0",
  "file": "promptcheck.toml",
  "started_at": "2026-11-30T10:00:00Z",
  "duration_ms": 1890,
  "exit_code": 1,
  "summary": { "total": 8, "passed": 6, "failed": 2, "errors": 0, "not_run": 0, "cached_answers": 0 },
  "results": [
    {
      "test": "capital-city", "tags": ["smoke"], "case": "country=France",
      "vars": { "country": "France", "capital": "Paris" },
      "model": "local", "provider": "local", "model_id": "your-local-model",
      "status": "pass", "passed_runs": 1, "required_passes": 1,
      "runs": [
        {
          "status": "pass", "answer": "Paris", "latency_ms": 128, "cached": false,
          "usage": { "input": 57, "output": 2, "total": 59 }, "cost_usd": null,
          "finish_reason": "stop", "http_attempts": 1,
          "assertions": [
            { "type": "equals", "label": "equals \"Paris\" (ignore case)", "verdict": "pass",
              "message": "", "deterministic": true }
          ]
        }
      ]
    }
  ]
}
```

`status` değeri `pass`, `fail` ya da `error`; bir kontrolün `verdict` değeri
`pass`, `fail` ya da `skip` olur. Yanıt alınamayan bir çalıştırmada `answer`
yerine `error` bulunur. İnsanlar için yazılmış `message` metinleri `--lang`
seçeneğine uyar.

**JUnit XML** (`--format junit` ya da `--junit rapor.xml`): her test için bir
`<testsuite>`, her model ve durum için bir `<testcase>`
(`name="local [country=France]"`, `classname` = test adı). Kontrol
başarısızlıkları `<failure type="assertion">`, istek hataları
`<error type="request">` olur ve yanıt `<system-out>` içindedir.
"Çalıştırılmadı" birleşimleri `<testsuites>` öğesinin `skipped` özniteliğinde
sayılır.

**Markdown** (`--format markdown` ya da `--markdown rapor.md`): özet, sonuç
tablosu, model karşılaştırması ve `diff` bloklarıyla başarısızlık ayrıntıları;
bir pull request yorumu ya da CI iş özeti için uygundur.

## CI'da çalıştırma

Her pull request'te dosyayı doğrulayan ve anahtarın erişilebilir olduğu yerde
testleri çalıştıran bir GitHub Actions işi:

```yaml
jobs:
  prompts:
    runs-on: ubuntu-latest
    env:
      OPENAI_API_KEY: ${{ secrets.OPENAI_API_KEY }}
    steps:
      - uses: actions/checkout@v4
      - name: promptcheck'i kur
        run: cargo install --git https://github.com/hytztrk-ux/promptcheck --locked
      - name: Doğrula
        run: promptcheck check
      - name: Prompt testlerini çalıştır
        if: env.OPENAI_API_KEY != ''
        run: |
          promptcheck run --no-cache --junit promptcheck.xml --markdown promptcheck.md
      - name: İş özeti
        if: always()
        run: test -f promptcheck.md && cat promptcheck.md >> "$GITHUB_STEP_SUMMARY" || true
```

Notlar:

- CI'da önbellek klasörü genellikle boş başlar, bu yüzden her çalıştırma
  modeli çağırır. Değişmeyen testlerin orada da ücretsiz olmasını
  istiyorsanız `.promptcheck/cache` klasörünü CI'ınızın önbellek eylemiyle
  geri yükleyebilirsiniz.
- "API'ye ulaşılamadı" ile "bir prompt bozuldu" durumlarını ayırmak
  istiyorsanız `3` çıkış kodunu kullanın.
- Hız sınırı olan bulut API'lerinde `concurrency` değerini makul tutun; 429
  yanıtları yeniden denenir, ama her deneme gecikme ekler.
