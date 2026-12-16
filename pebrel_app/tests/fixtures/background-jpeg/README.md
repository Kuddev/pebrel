# Non-interleaved baseline JPEG

`non-interleaved.jpg` is the 640 × 640 regression sample from zune-image's
`test-images/jpeg/baseline_non_interleaved.jpg` at commit
`0346b875169ed528e206441c97899d99002e17ca`.

Source: https://github.com/etemesi254/zune-image/pull/421

Upstream is MIT / Apache-2.0 / Zlib licensed. This sample reproduces the decoder's
green horizontal bands when separate Y/Cb/Cr scans use vertical subsampling.
The wallpaper regression checks neutral pixel values independently verified with
libjpeg, and covers both full wallpaper and thumbnail preparation.
