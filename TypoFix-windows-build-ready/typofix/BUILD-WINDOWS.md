# Build Native Auto Correct for Windows

This project includes `.github/workflows/build-windows.yml` to build a Windows x64 release on a GitHub-hosted Windows runner.

1. Create a GitHub repository and upload/push the contents of this folder to its `main` branch.
2. Open the repository's **Actions** tab.
3. Select **Build Native Auto Correct for Windows** and choose **Run workflow** (or wait for the push-triggered build).
4. When the run completes, open it and download the `Native Auto Correct-Windows-x64` artifact.
5. Extract the artifact. Keep `native-auto-correct.exe` alongside the dictionary and text files included in the artifact.

The workflow uses `cargo build --locked --release`. A successful build is not guaranteed until the workflow completes; compiler errors, if any, will appear in the Actions log.
