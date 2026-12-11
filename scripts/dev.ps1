# Runs a command with everything whisper.cpp needs to compile on Windows:
#   powershell -File scripts/dev.ps1 cargo build --release
$ErrorActionPreference = 'Stop'

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'Visual Studio C++ build tools not found' }
& "$vs\Common7\Tools\Launch-VsDevShell.ps1" -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null

if (-not $env:VULKAN_SDK) { $env:VULKAN_SDK = [Environment]::GetEnvironmentVariable('VULKAN_SDK', 'Machine') }
if (-not $env:VULKAN_SDK) { throw 'Vulkan SDK not found: winget install KhronosGroup.VulkanSDK' }
if (-not $env:LIBCLANG_PATH) { $env:LIBCLANG_PATH = 'C:\Program Files\LLVM\bin' }
$env:PATH = "$env:VULKAN_SDK\Bin;$env:PATH"

# The Visual Studio generator exceeds the 260 character path limit; Ninja does not.
$env:CMAKE_GENERATOR = 'Ninja'
# whisper.cpp must use the same static C++ runtime as the Rust code (.cargo/config.toml).
$env:CMAKE_MSVC_RUNTIME_LIBRARY = 'MultiThreaded'
$env:CMAKE_POLICY_DEFAULT_CMP0091 = 'NEW'
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = 'C:\dk' }

if ($args.Count -eq 0) { throw 'usage: dev.ps1 <command> [arguments]' }
$command = $args[0]
$rest = @($args | Select-Object -Skip 1)
& $command @rest
exit $LASTEXITCODE
