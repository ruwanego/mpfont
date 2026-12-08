# Third-party components

| Path | Origin | License |
|---|---|---|
| `vendor/mplib/` (MetaPost `.w` sources, `avl.c/h`, `lmplib.c`) | TeX Live SVN, `Build/source/texk/web2c/mplibdir` (revision in `vendor/mplib/UPSTREAM`) | Public domain (see header of `mp.w`; `avl.*` and `lmplib.c` carry their own headers) |
| `vendor/mplib/decNumber.*`, `decContext.*` | IBM decNumber, via TeX Live | ICU License (header of each file) |
| `mp/mpost.mp` | TeX Live `Master/texmf-dist/metapost/base/mpost.mp` (default preload: `input plain`) | Public domain (file header) |
| `vendor/cweb/` | [CWEB](https://github.com/ascherer/cweb) 4.12.2 by Silvio Levy and Donald E. Knuth (revision in `vendor/cweb/UPSTREAM`); build tool only, not linked into mpfont | CWEB license (file headers): verbatim copies allowed; modified versions must be renamed. build.rs builds a patched copy named `mpf-ctangle` |
| `mp/plain.mp` | TeX Live `Master/texmf-dist/metapost/base/plain.mp` | Public domain (file header) |
| `mp/mfplain.mp` | TeX Live `Master/texmf-dist/metapost/base/mfplain.mp` (same copy as `test/ref/base`) | Public domain (file header) |
| `mp/plain_ex.mp` | MetaType1 `plain_ex.mp` v0.47, as distributed in [Nupuram](https://gitlab.com/smc/fonts/Nupuram) `sources/` | MIT, see `mp/plain_ex.LICENSE.md` |
| `mp/cmr10.tfm` | TeX Live `Master/texmf-dist/fonts/tfm/public/cm/cmr10.tfm` (Computer Modern, D. E. Knuth) | Knuth license: free use, no modified files under the same name |

`vendor/mplib/` is only changed by `scripts/sync-mplib.sh` (locally or via the
`Sync mplib from TeX Live SVN` workflow). Do not edit it by hand; adapt through
shims, stubs and CWEB change files outside `vendor/`.

Test data in `test/ref/` comes from TeX Live SVN (revision in
`test/ref/REVISION`): the MetaPost trap test (`triptrap/`), the MetaPost
manual and tutorial sources and the macro packages in `metapost/base`. All
are public domain according to their headers or README; the manual's README
asks that John Hobby stay credited as author of the manual and mpgraph.

`test/ref/mf/` holds Donald E. Knuth's METAFONT sources of the logo and
Computer Modern fonts and their TFM files (TeX Live `fonts/source/public`,
`fonts/tfm/public`), unmodified. Knuth's terms: they may be used and
distributed freely, but changed versions must not keep the same file names.

Rust crates (linked into mpfont): clap, norad and their dependencies;
see `Cargo.lock`. norad: MIT OR Apache-2.0 (linebender).
