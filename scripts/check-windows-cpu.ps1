param(
    [ValidateSet('debug', 'release')]
    [string]$Profile = 'release',
    [string]$TargetDir = 'target'
)

$ErrorActionPreference = 'Stop'
$outputDir = Join-Path $TargetDir $Profile
$cacheFiles = @(Get-ChildItem "$outputDir/build/whisper-rs-sys-*/out/build/CMakeCache.txt" -File)
if (!$cacheFiles.Count) { throw 'Missing whisper.cpp build configuration' }

foreach ($cache in $cacheFiles) {
    $settings = Get-Content -LiteralPath $cache.FullName
    foreach ($feature in 'NATIVE', 'AVX', 'AVX2', 'AVX512', 'FMA', 'F16C') {
        if ($settings -notcontains "GGML_${feature}:BOOL=OFF") {
            throw "Expected GGML_$feature disabled in $($cache.FullName)"
        }
    }
    # Native detection can override the cache values during configuration.
    $project = Join-Path $cache.DirectoryName 'ggml/src/ggml.vcxproj'
    if ((Test-Path $project) -and (Select-String -LiteralPath $project -Pattern 'AdvancedVectorExtensions|/arch:AVX')) {
        throw "Non-portable MSVC options in $project"
    }
}

# Regression check for the specific VCVTUSI2SS instruction that crashed
# MeetPulse 1.4.8 at RVA 0x1c165ae. The link address changes on each build.
$exe = (Resolve-Path "$outputDir/meetpulse.exe").Path
$bytes = [IO.File]::ReadAllBytes($exe)
$encoding = [Text.Encoding]::GetEncoding(28591)
$sequence = $encoding.GetString([byte[]](0x62,0xf1,0xfe,0x08,0x7b,0x44,0x24,0x09))
if ($encoding.GetString($bytes).Contains($sequence)) {
    throw 'Found the AVX-512 instruction from the 1.4.8 startup crash'
}
Write-Output "Windows CPU compatibility checks passed for $exe"
