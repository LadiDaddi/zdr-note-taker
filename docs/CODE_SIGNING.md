# Code signing policy

[Back to the README](../README.md)

**Status: no release is signed yet.** This project plans to ask [SignPath Foundation](https://signpath.org) for free code signing for open-source projects once it is better known. It has not been accepted, and nothing here is endorsed by them. Until that changes, check your download [as the README describes](../README.md#installing).

If it is accepted, the rest of this page applies from the first signed release, and the README will say: "Free code signing provided by SignPath.io, certificate by SignPath Foundation".

## What is signed

- The Windows installer, and the program and uninstaller inside it.
- Only files built by [this repository's GitHub workflow](../.github/workflows/build-installers.yml) from a commit that is public here. Nothing built on someone's own computer.
- Product name and version are the same in each signed file.
- Files from other projects, such as ONNX Runtime and llama.cpp, are included as their makers released them. They are not signed in this project's name. [Where they come from](../SECURITY.md#models).
- macOS and Linux files are not covered.

## Who does what

| Role | Who |
|---|---|
| Author: may change the code | [LadiDaddi](https://github.com/LadiDaddi) |
| Reviewer: checks changes from others before they are merged | [LadiDaddi](https://github.com/LadiDaddi) |
| Approver: approves each release for signing, by hand | [LadiDaddi](https://github.com/LadiDaddi) |

Everyone with a role must use multi-factor authentication on GitHub and SignPath. One person has all three roles, so nobody else checks their work. Much of the code was written with AI.

## Privacy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

- It downloads its models from Hugging Face when you start the download.
- It asks GitHub for the newest version when you click Check for updates.
- Hugging Face and GitHub see your internet address when that happens. [Hugging Face's privacy policy](https://huggingface.co/privacy), [GitHub's privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).
- Markdown notes leave your computer if you keep them in a folder that syncs.
- The Windows web view that draws the window is Microsoft's software with [its own behavior](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy).

What is kept on your computer is in [the README](../README.md#more). What changes on your system is in [SECURITY.md](../SECURITY.md#permissions). [How to uninstall](../README.md#installing).

## Report a misuse

If a signed file looks wrong, use Security > Report a vulnerability on this repository. If it carries SignPath Foundation's name, also write to support@signpath.io.
