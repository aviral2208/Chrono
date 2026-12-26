# Chrono Windows distribution

Local unsigned previews only. Nothing in this procedure publishes, signs,
registers startup or installs Chrono. Use a disposable Windows x64 VM or
isolated profile for MSI testing. Never point tests at normal history.

## Build

From the checkout root, use 64-bit Windows PowerShell 5.1 or PowerShell 7,
Rust with the x86_64-pc-windows-msvc target, Visual Studio C++ Build Tools,
and a Windows SDK. The script needs dumpbin, rc.exe, makecab, expand and
Windows Installer automation. Use the x64 Developer shell for custom tool
locations. Set RC to the full SDK rc.exe path if needed.

```powershell
.\scripts\package-windows.ps1
Get-Content .\dist\SHA256SUMS.txt
```

Cargo builds the locked dashboard and daemon with a static MSVC runtime
in a separate target tree. The packaged build still needs Windows system DLLs.
Rebuild to pick up runtime updates. Packaging rejects common dynamic VC
runtime imports, unexpected metadata and unsupported MSI versions. Keep the
Cargo version numeric for now. Use a new increasing MSI version before each
distributed upgrade. Do not distribute multiple builds of one product version.
Each build has a fresh package code. Cabinet and ZIP timestamps can vary.
The command replaces local preview outputs and checks both final hashes.

If verification reports an unexpected publisher, check the company and
copyright in both EXEs against `crates/windows_resources.rs`. If the source
is correct but generated resources are stale, close any running build
processes and rebuild the affected Cargo outputs from the repository root.

```powershell
cargo clean --offline --release -p screentime-app -p screentime-daemon
.\scripts\package-windows.ps1
```

This removes local release build outputs for those crates. Rebuild local
shortcuts separately if needed. Keep the publisher check enabled.

Use only freshly packaged artifacts for distribution review. Rust can
embed absolute source paths in diagnostics, even in optimized executables.
The packaging script remaps the user profile, Cargo home, workspace and
target directory, then checks both binaries for those prefixes in UTF-8
and UTF-16LE. This check covers known build paths. Review other metadata
and notices separately. Keep ordinary Cargo builds, `Chrono-local` and
older test fixtures private.

Only the two executables and five text files enter the shared payload.
No demo, personal data, sample logs, CLI, PDB or entire target folder.
The portable ZIP adds Chrono.cmd. Extract to a writable directory and run
that launcher to keep data in Data. The launcher passes an explicit database
path. Starting the dashboard EXE directly selects ordinary profile storage.
Disable Windows startup before moving a portable copy. Never redistribute
a used portable folder. For showing synthetic history use Chrono-local instead.

## Choice of installer

| Option | Trade-off |
|---|---|
| Per-user MSI (selected) | Native installation database, Start menu, repair and major upgrades. About 12 MiB compressed here. No extra installer engine. Hand-authored tables need validation on Windows. |
| NSIS | Small installer, user execution level and mostly zlib-licensed tooling. Additional compiler and more custom upgrade and removal logic. Size unmeasured. |
| MSIX | Managed package identity and updates. Requires trusted signing for deployment and review of registry and startup behavior. Size unmeasured. |

The MSI uses LocalAppDataFolder/Programs/Chrono, a per-user HKCU marker
and a non-advertised Start menu shortcut. No ALLUSERS setting. A stable
UpgradeCode relates releases. FindRelatedProducts detects older versions,
a launch condition blocks downgrades and RemoveExistingProducts runs after
InstallInitialize. There is no forced process termination. Close both
processes before upgrading. Test file-in-use UI and rollback in a VM.
On ordinary removal the MSI checks the quoted startup executable prefix
in HKCU Run. A matching entry should block removal until the user disables
Start with Windows via Chrono. It deliberately avoids deleting an unrelated
copy's entry. This guard is unverified. No automatic startup cleanup claimed.
History and preferences are outside the MSI component and should survive.
For intentional deletion use Data & privacy before uninstalling. Clearing
history leaves preferences and logs and is not a secure erase.

## Verification and remaining release gates

The build opens the MSI read-only, checks metadata and table relationships,
extracts its embedded cabinet and compares each file with staging by SHA-256.
It separately expands the ZIP and checks payload, file count and launcher.
These are structural checks. They cannot establish installer behavior.

Run ICE on both trusted builds with the Windows SDK's x86 MsiVal2,
EvalCom2 and darice.cub. The SDK bin directory may contain the validator
as MsiVal2-x86_en-us.msi. Use the paths to the configured validator and
cube. The helper uses a fresh copy under target and prints the report path.

```powershell
./scripts/package/validate-ice.ps1 -Msi ./old/Chrono-0.1.0-windows-x64.msi -Validator $msival2 -Cube $darice
./scripts/package/validate-ice.ps1 -Msi ./new/Chrono-0.1.1-windows-x64.msi -Validator $msival2 -Cube $darice
```

Review warnings even on exit zero. The seven ICE91 warnings are expected
only while installation is exclusively per-user. Keep validation.psv in
sync with the authored columns. It records the standard MSI _Validation
fields through Set, separated by pipes with trailing nulls omitted.
Constraints follow the Windows SDK Orca MSI schema for shared columns
and the [RemoveFile table](https://learn.microsoft.com/en-us/windows/win32/msi/removefile-table)
for uninstall cleanup. Never use a wildcard to remove the shared Programs folder.

Keep each build with its own SHA256SUMS.txt. Before transferring the pair,
run this read-only check on the build host. It checks numeric ordering,
shared upgrade identity and distinct product and package codes.

```powershell
./scripts/package/check-upgrade.ps1 -Older ./old/Chrono-0.1.0-windows-x64.msi -Newer ./new/Chrono-0.1.1-windows-x64.msi
```

Use a fresh VM snapshot and record the Windows build, versions, checksums
and results. Keep verbose logs private. Run Windows Installer ICE validation
before distributing. The following checks are pending.

1. As a standard user, install the older numeric build. Verify no elevation,
   only current-user files and shortcut, and no tracking before consent.
2. Launch from Start, choose tracking and check tray plus dashboard. Record
   preferences and aggregate totals on disposable data. Opt into startup
   and sign out and in. Verify a single tracker and correct database.
3. Attempt a higher-version install while running. Check Windows file-in-use
   handling. Cancel and verify the existing version. Quit via the tray and
   retry. Verify exactly one installed product, history, settings and startup.
   Check downgrade rejection. Simulate a failed upgrade on a VM snapshot.
4. Test missing or damaged files and Windows Installer repair. Test on a
   clean x64 machine without separately installed VC++ redistributables.
5. Uninstall with startup enabled. Verify the guard, turn startup off and
   retry. Confirm shortcut, binaries, product registration and matching Run
   value are gone. Verify retained history on reinstall. Separately check an
   unrelated startup entry is left alone. Test explicit deletion only on
   disposable data.
6. Exercise the portable launcher with spaces, missing files, a read-only
   folder, a moved Data directory and a second Windows account.

Record results in the [VM worksheet](vm-verification.md). Repeat with the
actual candidate and previous distributed build before shipping.

## Attribution, audit and signing

- Aviral Varma is the copyright holder and publisher. Original Chrono code,
  the clock logo and demo screenshots use MIT OR Apache-2.0. See the
  [logo and screenshot provenance](windows-release.md#logo-and-screenshot-provenance)
  record for the verified origins. Packaging checks the MSI manufacturer
  and author and both executable credits. These fields do not authenticate
  the publisher. The previews are unsigned.
- Chrono uses the in-app attribution option in section 2(a) of the
  [Slint desktop licence](https://slint.dev/legal/royalty-free/2.0/).
  Keep the official AboutSlint component reachable from Settings > About.
  Verify the rendered panel before distribution. Section 2(b) offers a
  public webpage badge as an alternative.
- Include Inter-OFL.txt with the static Inter instances. Review naming of
  modified fonts if the upstream licence changes. The bundled licence
  declares no [Reserved Font Name](https://openfontlicense.org/open-font-license-official-text/).
  Preserve the embedded font credits and the separate OFL text. Third-party.txt collects declared
  licences, packaged texts and versioned sources, including MPL option-ext.
  The extra MIT texts come from taffy commit 0064bd54cbe38bf1d8bcd6ec6ab0704d45fb048a
  and rspolib commit 8170d99ebad29d894712ccb3dc6d0be2198d3055. Clipboard-win
  uses the common Boost 1.0 text. Before shipping binaries, verify the
  builder's licence and applicable [Microsoft redistribution terms](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution)
  for the static runtime. Source publication does not include that runtime.
- Targeted RustSec checks found rusqlite 0.43.0 and libsqlite3-sys 0.40.0
  beyond the patched thresholds for RUSTSEC-2021-0128 and RUSTSEC-2026-0459.
  A current full cargo audit of Cargo.lock remains mandatory before release.
  See the [release log](windows-release.md#local-release-review) for the
  full lockfile findings and follow-up.
- Unsigned previews can trigger SmartScreen. Do not disable protection.
  For an authorized release, choose a trusted code-signing service or
  certificate, sign and timestamp the staged executables before assembly,
  sign the MSI after assembly, verify signatures and regenerate checksums.
  No certificate or signing credentials were created.

## Reviewing dependency changes

Windows CI and packaging compare the app and daemon's normal and build
dependencies with [the inventory](../scripts/package/windows-dependencies.txt).
Each line records a name, exact version and declared licence expression.
The initial inventory covers 317 versions. It excludes unrelated workspace
tools and test-only dependencies. The release workflow separately installs
cargo-audit 0.23.0 and checks the entire lockfile before creating packages.

After a dependency update, run this from the repository root in PowerShell.

```powershell
New-Item -ItemType Directory -Force target | Out-Null
./scripts/package/notices.ps1 -Destination "$PWD/target/Third-party.txt" -CandidateInventory "$PWD/target/candidate.txt"
git diff --no-index --ignore-space-at-eol scripts/package/windows-dependencies.txt target/candidate.txt
```

The script writes the candidate before rejecting differences. Check that
the candidate came from this run. Review added and removed versions against
Cargo.lock, the upstream licence texts, copyright notices and source links.
Check both terms for compound AND expressions, including dpi and unicode-ident.
For changes to Slint, option-ext, clipboard-win, taffy or rspolib, also
review the special handling in notices.ps1. After review, replace the
inventory with the candidate and rerun the command to generate the notices.
Review the resulting text with the package before committing the update.

Run `cargo audit --file Cargo.lock` with a current advisory database and
review warnings as well as failures. An unavailable database leaves this
check pending. A matching inventory alone says nothing about advisories.

## References

- [Installation context](https://learn.microsoft.com/en-us/windows/win32/msi/installation-context)
- [MSI summary flags](https://learn.microsoft.com/en-us/windows/win32/msi/word-count-summary)
- [Upgrade table](https://learn.microsoft.com/en-us/windows/win32/msi/upgrade-table)
- [Windows Installer restart handling](https://learn.microsoft.com/en-us/windows/desktop/Msi/using-windows-installer-with-restart-manager)
- [NSIS user level](https://nsis.sourceforge.io/Reference/RequestExecutionLevel) and [licensing](https://nsis.sourceforge.io/License)
- [MSIX signing](https://learn.microsoft.com/en-us/windows/msix/package/sign-msix-package-guide)
- [SmartScreen](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation) and [SignTool](https://learn.microsoft.com/en-us/windows/desktop/seccrypto/signtool)
- [Slint 2.0](https://slint.dev/legal/royalty-free/2.0/) and [MPL 2.0](https://www.mozilla.org/en-US/MPL/2.0/)
- [RustSec](https://rustsec.org/), [rusqlite](https://rustsec.org/advisories/RUSTSEC-2021-0128.html) and [libsqlite3-sys](https://rustsec.org/advisories/RUSTSEC-2026-0459)
