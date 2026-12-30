# NeT for VS Code

Highlighting, errors as you type, type information on hover, go to definition, completion, formatting and a run button for `.nt` files.

The extension uses the `net` command. If it is not on your `PATH`, set `net.path` in the settings.

Build and install from this folder:

```sh
npm ci
npx vsce package
code --install-extension net-lang-0.1.0.vsix
```
