# What the web app's files find here

`src/web` holds files of the web app (fleetyards/fleetyards) byte for byte, at the paths they have
there. What they import and the overlay does not copy is written here, at the same path, as small as
they need it: the API goes through the Rust side, texts are English only, icons are Font Awesome Free.

`scripts/web-shared.mjs` compares both with the web app. Never edit `src/web`: change the file in the
web app, then run `node scripts/web-shared.mjs --update`.
