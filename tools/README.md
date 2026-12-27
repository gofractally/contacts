# Contacts browser development

Open the repository in PsiDE and use **Build**. The browser source entry is `ui/src/main.tsx`. In **Tests**, run all 61 browser cases or rerun any individual check. These checks exercise lists, editing, imports and exports, invitation records, approvals and prepared query bytes. They use the browser DOM and local fixtures. The separate [Home scenario](../tests/devices.users.json) builds the real Contacts Wasm and checks private sync, offline changes and reconnects on a disposable test chain. Deployments and live network transactions require separate integration checks.

For a strict check from a shell, set `PSIDE_SDK` to the directory containing PsiDE's `host.mjs`, `typecheck.mjs` and `sdk/` directory.

```sh
node tools/typecheck.mjs "$PSIDE_SDK"
```

## Prepared queries

The SDK prepares `ui/src/queries/*.graphql` using the checked-in client schema under `rust/`. The generated TypeScript modules and the matching PSIO JavaScript runtime are in the repository. The binary fixtures come from the plugin's wire tests. Run this command without `--check` to regenerate queries and refresh the runtime after an SDK, schema or query change.

```sh
node tools/prepare-ui.mjs "$PSIDE_SDK" --check
```

## Updating UI packages

The optional maintenance tools under `tools/ui` lock the dependencies for the vendored browser modules, TypeScript declarations, stylesheet and license notices. PsiDE builds the committed outputs directly and does not install or run npm packages.

```sh
cd tools/ui
npm ci --ignore-scripts
node prepare.mjs --check
```

Omit `--check` to regenerate the outputs after changing imports, dependencies or Tailwind classes. Commit the lockfile and generated files together.
