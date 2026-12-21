# FileSqueezer

Office (`.xlsx`, `.docx`, `.pptx`) və PDF fayllarını ölçü limitindən (susmaya görə **5 MB**) aşağı salan Windows masaüstü proqramı. Faylın içindəki şəkillər yenidən sıxılır; vərəqlər, slaydlar, mətn, düsturlar, səhifələr və şəkillər faylda qalır. Orijinal fayl heç vaxt dəyişdirilmir — yanında yeni `*_squeezed` nüsxəsi yazılır.

## Xüsusiyyətlər

- Dəstəklənən formatlar: `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.docx`, `.docm`, `.dotx`, `.dotm`, `.pptx`, `.pptm`, `.potx`, `.ppsx`, `.pdf`.
- **OOXML** paketlərində (`word/media`, `xl/media`, `ppt/media`):
  - Şəffaf olmayan PNG/BMP fotoşəkillər yüksək keyfiyyətli JPEG-ə çevrilir.
  - JPEG-lər yenidən sıxılır.
  - `.rels` əlaqələri və `[Content_Types].xml` avtomatik yenilənir.
  - Şəffaflığı olan PNG-lər və digər bütün fayllar toxunulmaz qalır.
- **PDF** fayllarında şəkil XObject-ləri yerində yenidən sıxılır; mətn və vektor qrafika dəyişmir. Maskalar, CMYK və dəstəklənməyən rəng fəzaları toxunulmur.
- Keyfiyyət pilləkəni: `92 → 88 → 84 → 78 → 72 → 64 → 56`. Nəticə hədəfə sığana qədər aşağı keyfiyyət yoxlanılır.
- İstəyə görə çox böyük şəkillərin ölçüsünü kiçiltmə (`3200 → 2400 → 1800 → 1400 px`), susmaya görə söndürülüb.
- Fayl sürüşdürüb buraxmaq (drag & drop) və komanda sətrindən fayl açmaq dəstəklənir.
- GitHub release-ləri vasitəsilə avtomatik yeniləmə yoxlaması və tək kliklə yeniləmə.
- Azərbaycanca interfeys.

## İstifadə

1. `FileSqueezer.exe` faylını işə salın.
2. Office və ya PDF faylını seçin (və ya pəncərəyə sürüşdürün).
3. Çıxış qovluğu boşdursa, nəticə giriş faylının yanında `ad_squeezed.<uzantı>` kimi yazılır.
4. Hədəf ölçünü (MB) təyin edin və **Faylı sıx** düyməsini basın.
5. Nəticədə hədəfə çatılıbsa yaşıl, çatılmayıbsa narıncı kart göstərilir; `Faylı göstər` və `Qovluğu aç` düymələri ilə nəticəni aça bilərsiniz.

## Məhdudiyyətlər

- Köhnə binar formatlar (`.xls`, `.doc`, `.ppt`) dəstəklənmir — onları əvvəlcə `.xlsx`, `.docx` və ya `.pptx` kimi saxlayın.
- Şifrəli və ya zədələnmiş PDF-lər aça bilməz; bu halda aydın xəta mesajı göstərilir.
- Şəffaf PNG-lər və CMYK JPEG-lər keyfiyyət itkisinin qarşısını almaq üçün olduğu kimi saxlanılır.

## Yeniləmə

Proqram işə düşəndə GitHub-dakı ən son release-i yoxlayır (`Amin2414/FileSqueezer`). Yeni versiya varsa, yuxarıda banner görünür; **Yenilə** düyməsi `FileSqueezer.exe` faylını yükləyir və proqram bağlandıqdan sonra köhnə faylı əvəz edib yeni versiyanı işə salır.

## Quraşdırma və yığım

```powershell
cargo test
cargo build --release
# nəticə: target\release\FileSqueezer.exe
```

Release yaratmaq üçün `vX.Y.Z` teqi ilə GitHub release-ə `FileSqueezer.exe` və `FileSqueezer-win64.zip` asset-lərini əlavə edin.
