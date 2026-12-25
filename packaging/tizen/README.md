# The Samsung TV package

`node packaging/tizen/build.mjs` makes `target/dist/valo-vX.Y.Z-samsungtv.wgt`, the app from [apps/tizen](../../apps/tizen/README.md) as a package a Samsung TV installs. It needs Node, `zip`, `unzip`, `curl` and `openssl`, not Tizen Studio. The release workflow runs it and attaches the package to the release, where TizenBrew Installer finds it as `Okaza03/Valo`.

- `config.xml`: the app's manifest. Its ids must never change.
- `index.html`: the page the installed app starts with. It runs the latest release from jsDelivr, or the packaged copy when that's as new or there's no internet.
- `icon.png`: `packaging/valo.svg` at 512×512.

## Signing

A package carries an author's and a distributor's signature. The distributor certificate is the public one from the Tizen SDK, which TVs up to Tizen 6.5 accept in Developer mode. For newer TVs, TizenBrew Installer replaces both signatures with ones made for that TV, so nothing here matters to them.

TVs up to Tizen 6.5 only install a package over an earlier one from the same author. To keep the author the same between releases, make one once and save the file's contents as the repository secret `VALO_TIZEN_AUTHOR`:

```sh
node packaging/tizen/build.mjs --new-author valo-tizen-author.pem
```

Keep the file somewhere safe and out of the repository. Without the secret each release gets a throwaway author; the app still installs and updates itself, but to install a newer package by hand on those TVs you have to delete Valo from the TV first.
