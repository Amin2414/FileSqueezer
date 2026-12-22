# FileSqueezer

Office (`.xlsx`, `.docx`, `.pptx` və s.), PDF və şəkil (`.png`, `.jpg`, `.jpeg`) fayllarını ölçü limitindən (susmaya görə **5 MB**) aşağı salan Windows masaüstü proqramı. Faylın içindəki şəkillər yenidən sıxılır; vərəqlər, slaydlar, mətn, düsturlar, səhifələr və şəkillər faylda qalır. Orijinal fayl heç vaxt dəyişdirilmir — yanında `<ad>_1.<uzantı>`, `<ad>_2.<uzantı>`, ... adı ilə yeni nüsxə yazılır.

Müəllif: **Amin İsmayılov**.

## Xüsusiyyətlər

- Dəstəklənən formatlar: `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.docx`, `.docm`, `.dotx`, `.dotm`, `.pptx`, `.pptm`, `.potx`, `.ppsx`, `.pdf`, `.png`, `.jpg`, `.jpeg`.
- Köhnə ikili formatlar (`.xls`, `.doc`, `.ppt`) dəstəklənmir.
- **Şəkil faylları** (`.png`, `.jpg`, `.jpeg`) birbaşa öz formatında yenidən kodlanır: JPEG-lərdə keyfiyyət və ölçü pilləkəni tətbiq olunur, PNG-lər itkisiz sıxılır və lazım gələrsə kiçildilir. Şəffaflıq və orijinal orientasiya qorunur; şəkil kiçilmirsə, orijinalın surəti yazılır.
- **OOXML** paketlərində (`word/media`, `xl/media`, `ppt/media`):
  - Şəffaf olmayan PNG/BMP fotoşəkillər yüksək keyfiyyətli JPEG-ə çevrilir.
  - JPEG-lər yenidən sıxılır.
  - `.rels` əlaqələri və `[Content_Types].xml` avtomatik yenilənir.
  - Şəffaflığı olan PNG-lər və digər bütün fayllar toxunulmaz qalır.
- **PDF** fayllarında şəkil XObject-ləri yerində yenidən sıxılır; mətn və vektor qrafika dəyişmir. Maskalar, CMYK və dəstəklənməyən rəng fəzaları toxunulmur.
- Keyfiyyət pilləkəni: `92 → 88 → 84 → 78 → 72 → 64 → 56 → 48 → 40 → 32 → 24 → 16`.
- Şəkillərin maksimum ölçüsü addım-addım azaldılır: `2400 → 1900 → 1500 → 1150 → 900 → 700 → 540 → 420 → 320 → 240 → 180 px` (əvvəlcə tam ölçü yoxlanılır).
- Hədəf ölçüyə çatmaq mümkün olmadıqda belə proqram ən kiçik mümkün nəticəni yazır və bunu "Maksimum sıxıldı" kimi göstərir.
- Faylın yanında boş olmayan ilk nömrə seçilir: `hesabat_1.pdf`, `hesabat_2.pdf`, `hesabat_3.pdf`, ... Mövcud fayllar heç vaxt üzərinə yazılmır.
- Çoxfayllı növbə: bir neçə fayl seçib sıxmaq, sürüşdürüb buraxmaq və ya Explorer-də çoxseçimlə sağ düymə menyusundan istifadə etmək olar. Bir neçə fayl eyni qovluqdan seçildikdə və çıxış qovluğu göstərilmədikdə proqram həmin qovluqda `Sıxılmış fayllar`, sonra `Sıxılmış fayllar_1`, `Sıxılmış fayllar_2`, ... adlı alt qovluq yaradır və nəticələri oraya yazır.
- Sıxma bitdikdə Explorer avtomatik açılmır; nəticə və ya qovluq yolu status sətrində göstərilir. Lazım olduqda hər faylın yanındakı **"Faylı göstər"** düyməsi ilə nəticəni Explorer-də görmək olar.
- Sıxma zamanı tək ümumi irəliləyiş çubuğu göstərilir; faiz göstəricisi və cari fayl adı çubuğun üstündə ayrıca yazılır.
- **"Hamısını ləğv et"** düyməsi cari faylı dayandırır, növbədə qalan bütün tapşırıqları saxlayır və yarımçıq/müvəqqəti çıxış fayllarını silir.
- Proqram kiçik pəncərə ilə açılır; logo pəncərə başlığında, tapşırıq çubuğunda və Explorer menyusunda görünür.
- **Görünüş ayarları:** pəncərənin yuxarı sağ küncündəki **"Görünüş"** düyməsi ilə mövzu seçilir — **İşıqlı**, **Qaranlıq** və ya **Gecə yarısı** (dərin tünd göy-qara-mavi vurğulu mövzu) — həmçinin interfeys ölçüsü (`90%`, `100%`, `110%`, `125%`). Seçim dərhal tətbiq olunur və `%LOCALAPPDATA%\FileSqueezer\settings.json` faylında yadda saxlanılır. Panel xaricində istənilən yerə klikləyəndə ayarlar özü bağlanır. İnterfeys ölçüsü dəyişdikdə tətbiq pəncərəsi də həmin nisbətdə kiçilir/böyüyür (məsələn, 100%-dən 90%-ə keçəndə boş sahə yığcamlaşdırılır).
- **Vizuallıq:** bütün düymələrin tintli çərçivəsi var; üzərinə gələndə və basılanda rəng və çərçivə yumşaq animasiya ilə dəyişir. Pəncərə və ayarlar paneli ləngiməsiz, dərhal görünür. Hər mövzu özünəməxsus vurğu (accent) rənginə malikdir.
- Yeniləmələr açılış zamanı GitHub-dan avtomatik yoxlanılır; yeni versiya varsa, modal pəncərə açılmır — yalnız pəncərənin altındakı kiçik sətirdə istəyə bağlı **"Yenilə"** düyməsi göstərilir.

## Quraşdırma (Windows 11)

1. `FileSqueezerSetup.exe` faylını işə salın (UAC təsdiqi tələb olunur).
2. Proqram `%LOCALAPPDATA%\Programs\FileSqueezer` qovluğuna quraşdırılır, iş masası və Başlat menyusunda qısayollar yaradılır.
3. Quraşdırma zamanı imzalama sertifikatı sistemə etibar edilir və **sparse MSIX** paketi qeydiyyata alınır. Bunun sayəsində Explorer-də ilk sağ klikdən (Windows 11-in yeni menyusundan) **"FileSqueezer ilə sıx"** funksiyası görünür.
4. Köhnə versiyaların yazdığı klassik `HKCU` shell əmrləri təmizlənir; Windows 11 paket əmrini "Show more options" menyusuna da özü əlavə etdiyi üçün eyni əmr iki dəfə görünmür.

## İstifadə

- **Explorer sağ düymə menyusu:** dəstəklənən fayl (və ya bir neçə fayl) seçin → sağ düymə → **"FileSqueezer ilə sıx"**. Proqram açılır, növbə avtomatik başlayır və nəticələri mənbə faylın yanına yazır. Bir neçə fayl seçilibsə, onlar eyni qovluqdadırsa, nəticələr avtomatik yaradılan `Sıxılmış fayllar` (və ya `Sıxılmış fayllar_1`, `_2`, ...) alt qovluğuna yazılır; nəticə yolu status sətrində göstərilir, Explorer avtomatik açılmır.
- **GUI:** `FileSqueezer.exe` faylını açın, faylları sürüşdürüb buraxın və ya "Fayl əlavə et..." düyməsini basın, istəsəniz çıxış qovluğunu və hədəf MB dəyərini dəyişin, sonra **"Sıx"** düyməsini basın. Görünüşü dəyişmək üçün yuxarı sağdakı **"Görünüş"** düyməsindən istifadə edin.
- **Əmr sətri:** `FileSqueezer.exe --squeeze "C:\yol\fayl.pdf" [daha çox fayl...]` — proqram açılır və göstərilən faylları növbəyə əlavə edib avtomatik sıxır.

Nəticə fayllar:

```
C:\sened\hesabat.pdf   →  C:\sened\hesabat_1.pdf
C:\sened\hesabat.pdf   →  C:\sened\hesabat_2.pdf

C:\sened\a.docx və b.xlsx (çoxseçim)  →  C:\sened\Sıxılmış fayllar\a_1.docx, b_1.xlsx
```

- **Portativ istifadə:** `FileSqueezer.exe` təkbaşına da işləyir (`.msix` və Explorer inteqrasiyası olmadan, yalnız GUI/CLI).
- **Yeniləmə:** Proqram açılışda GitHub-dakı ən son release-i avtomatik yoxlayır. Yeni versiya varsa, pəncərənin altında kiçik bir sətirdə "Yenilə" düyməsi görünür (heç bir popup açılmır); istəsəniz `FileSqueezer.exe` faylını avtomatik yeniləyə bilərsiniz.
- **Silinmə:** Windows "Tətbiqlər" bölməsindən və ya quraşdırma qovluğundakı `FileSqueezerSetup.exe --uninstall` əmri ilə (səssiz rejim: `/S`) bütün fayllar, MSIX paketi, sertifikat və qeydiyyat yazıları silinir.

## Qurulma (developer)

Tələblər: Rust (MSVC toolchain), Windows 10/11 SDK (`rc.exe`, `makeappx.exe`, `signtool.exe`) və `Cert:\CurrentUser\My` anbarında kod imzalama sertifikatı (susmaya görə barmaq izi `36E3879509142401F8956EA5BAC2CFA8674FF1B5`, `FS_SIGN_THUMBPRINT` ilə dəyişdirilə bilər).

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1
```

Skript formatlaşdırma, testlər, release build-lər, MSIX qablaşdırma/imzalama və `FileSqueezerSetup.exe` hazırlanmasını yerinə yetirir. Nəticələr `dist\` qovluğunda olur:

- `FileSqueezerSetup.exe` — quraşdırıcı/silinmə proqramı
- `FileSqueezer.exe` — əsas GUI/CLI proqramı
- `FileSqueezerExplorer.dll` — Explorer `IExplorerCommand` COM serveri
- `FileSqueezer.msix` — imzalanmış sparse MSIX paketi
- `FileSqueezer.ico`, `FileSqueezer.cer` — ikon və açıq sertifikat
- `FileSqueezer-win64.zip` — portativ ZIP

## Layihə strukturu

- `src\` — GUI (`main.rs`), sıxma məntiqi (`squeeze.rs`), yeniləmə (`update.rs`)
- `explorer\` — Windows 11 üst səviyyə kontekst menyusu üçün COM DLL (`IExplorerCommand`)
- `installer\` — `FileSqueezerSetup.exe` quraşdırıcı/silinmə proqramı (payload Rust binary daxilində ZIP kimi saxlanılır)
- `assets\` — logo/ikon, manifestlər, sparse MSIX manifesti, sertifikat
- `scripts\build-release.ps1` — tam release pipeline
