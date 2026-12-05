# The Deck

The Deck is NikBrowse's persistent browser UI. The address bar, browser menu, workspace tabs, and page actions surround the current website. Bookmarks, history, downloads, settings, and the tab board appear in the same content area.

The native browser compiles these assets into its binary and serves them from a dedicated `nikbrowse://deck` origin. Rust owns navigation, tab state, profile records, permissions, and the lifetime of native BrowserViews. The Deck sends commands through `js/native.js` and displays browser-pushed state.

The web preview uses in-browser sample data. Its site embedding depends on the site's framing policy, and native actions such as private tabs and developer tools are hidden.

```sh
python3 -m http.server 3000 --directory frontend
```

The shell markup is in `index.html`, the visual styles are in `css/styles.css`, and `js/app.js` connects the controls and stage to the native browser. The home page, Board, and browser data views are in `js/pages.js`.
