# phantomskill-cli

PhantomSkill binary: routes AI-agent tasks to a few security-scanned skills instead of loading every skill. Run `phantomskill init` after install to fetch the scanner and model bundles.

> `cargo install phantomskill-cli` installs only the binary. You still must run `phantomskill init` once to download and verify the scanner and model bundles (about 71-96 MB depending on platform) before routing works. The one-line installer in the repository README does this for you.

Part of [PhantomSkill](https://github.com/fhria5/phantomskill), a fail-closed skill router for AI agents. Apache-2.0.
