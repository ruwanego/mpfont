# Third-party components

| Path | Origin | License |
|---|---|---|
| `vendor/mplib/` (MetaPost `.w` sources, `avl.c/h`, `lmplib.c`) | TeX Live SVN, `Build/source/texk/web2c/mplibdir` (revision in `vendor/mplib/UPSTREAM`) | Public domain (see header of `mp.w`; `avl.*` and `lmplib.c` carry their own headers) |
| `vendor/mplib/decNumber.*`, `decContext.*` | IBM decNumber, via TeX Live | ICU License (header of each file) |
| `mp/plain.mp` | TeX Live `Master/texmf-dist/metapost/base/plain.mp` | Public domain (file header) |
| `mp/plain_ex.mp` | MetaType1 `plain_ex.mp` v0.47, as distributed in [Nupuram](https://gitlab.com/smc/fonts/Nupuram) `sources/` | MIT, see `mp/plain_ex.LICENSE.md` |
| `mp/cmr10.tfm` | TeX Live `Master/texmf-dist/fonts/tfm/public/cm/cmr10.tfm` (Computer Modern, D. E. Knuth) | Knuth license: free use, no modified files under the same name |

`vendor/mplib/` is only changed by `scripts/sync-mplib.sh` (locally or via the
`Sync mplib from TeX Live SVN` workflow). Do not edit it by hand; adapt through
shims, stubs and CWEB change files outside `vendor/`.
