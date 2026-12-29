# Contacts browser development

Open the repository in PsiDE and use **Build**. The browser source entry is `ui/src/main.tsx`. In **Tests**, run the full browser suite or rerun any individual check. These checks exercise lists, editing, imports and exports, invitation records, approvals, public profiles, private cards, app permissions, local blocks and prepared query bytes. They use the browser DOM and local fixtures. Deployments and live network transactions require separate integration checks.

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

## Native client tests

The browser and release builds above use the SDK. To run the additional Rust client and terminal tests, place a Psibase source checkout beside this repository at `../psibase` and the matching PSIO checkout under `../psibase/external/psio`. The tested revisions are Psibase `667421352818a4148d87aa33d0eacd1963769065` and PSIO `c9504032f069cdb49c6d6b7f6cf6a7add4a0413d`. Use an output directory outside the repository to keep the app source unchanged.

```sh
cargo test --manifest-path rust/Cargo.toml --workspace --locked --target-dir ../contacts-test-target
```

The native workspace does not exercise transactions on a live network. Keep chain and host integration checks separate.

## Live directory test

The `check_directory` example exercises the deployed service via a local Unix socket. It **creates a new account with auth-any and writes two versions of its public keys** on a disposable local test chain only. Set `PSINET_HOST` to the local chain host, for example `pgstage.localhost`. It defaults to `playtest.localhost`. It uses a random account name with `requireNew`, checks the expected chain ID before each transaction, and keeps the two temporary private seeds in the process. No wallet is involved.

Use the native source layout above with the matching `psibase` command, a registered Contacts HTTP server, and its deployed service schema. Set `SOCKET` to the node's Unix socket and `CHAIN_ID` to the independently verified test chain ID in hexadecimal.

```sh
cargo build --manifest-path rust/Cargo.toml --locked --example check_directory --target-dir ../contacts-test-target
../contacts-test-target/debug/examples/check_directory --disposable-playtest "$SOCKET" "$CHAIN_ID" "$(command -v psibase)"
```

The probe checks a current application signature, rejects a changed message, rotates keys, and verifies both the historical and current signatures. The public read returns only the two requested application signing keys and their versions.
