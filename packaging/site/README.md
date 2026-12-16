# Website

The site at <https://okaza03.github.io/Valo/>: one plain page. `index.html` holds the content, `src/style.css` the styles, and `src/main.ts` a little script that fills the download cards from the release's files and points the big button at the best one for the visitor's system. Without JavaScript every card links to the release page.

```
npm ci
npm run dev      # http://localhost:5173
npm run build    # dist/, which packaging/flatpak/publish-repo.sh publishes
```

- `public/`: the logo, the demo clip (`demo.mp4`, its first frame `demo-poster.jpg`) and the link-preview picture (`og.jpg`, 1200×630).
- `index.html` holds `@BASE@`, `@DL@`, `@TAG@` and `@VERSION@`, which `publish-repo.sh` fills in. Left as they are (`npm run dev`), the page asks GitHub for the latest release.
- `classify()` in `src/main.ts` sorts release files into platforms by name. Keep it in step with the names the release workflow uploads.

Merging a change here into main deploys it through `.github/workflows/pages.yml`, without a release.
