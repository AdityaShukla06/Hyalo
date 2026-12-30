# What Windows says about the download

The files of Hyalo are not signed. This page explains what you will see, why, and how to check a file yourself.

## What you will see

- **"Windows protected your PC".** Microsoft Defender SmartScreen shows this for programs it has not seen often. "More info" shows the name of the file and
  "Unknown publisher". "Run anyway" starts it, if you have decided that you trust it.
- **The browser** may say that the file is not often downloaded and ask whether to keep it.
- **Smart App Control**, on PCs where it is on, may block the file with no way around it. Then this version of Hyalo is not for that PC. Please do not switch
  protection off for it.

The warning does not say that something is wrong with the file. It says that Windows does not know who made it. A signature would show a name there; the
warning itself goes away only after many people have used a file, and every new unsigned version starts from zero.
([Microsoft on SmartScreen](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation))

## How to check a file

1. Download only from the [releases of this repository](https://github.com/AdityaShukla06/Hyalo/releases).
2. Work out the sum in PowerShell and compare it with `SHA256SUMS.txt` of the same release, or with the one GitHub shows beside the file:

   ```powershell
   Get-FileHash .\hyalo.exe -Algorithm SHA256
   ```

3. If you would rather trust nobody, build it: the [README](../README.md#build-it) needs two commands. The files of a release are built in the open by
   [release.yml](../.github/workflows/release.yml).

The updater does the second step by itself and runs nothing that does not match.

## Ways to sign it

As of December 2026:

| Way | Price | Who can have it |
|---|---|---|
| [SignPath Foundation](https://signpath.org/terms) | free | Open-source projects that are already released, documented and maintained, with automated builds and a page about signing. They decide |
| [Certum for open source](https://shop.certum.eu/open-source-code-signing-on-simplysign.html) | EUR 49 in the cloud, [EUR 69 with a card](https://shop.certum.eu/open-source-code-signing.html) | A single developer who proves who they are |
| [Azure Artifact Signing](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) | from USD 9.99 a month | Single developers in the USA and Canada only; companies in a list of countries |

None of these removes the SmartScreen warning at once. They put a name in it, and trust can grow from one version to the next.
