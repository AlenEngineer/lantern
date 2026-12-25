# Puts the Windows download together in a folder, then zips it:
#
#   lantern.exe, with the web UI built into it. It shows in the WebView2
#   that Windows 10 and 11 come with, which plays the videos too;
#   pdftoppm.exe and its DLLs, from poppler, which turns PDFs into pictures.
#   They sit beside lantern.exe because that is where Windows looks when the
#   app runs `pdftoppm`: in a folder of their own it wouldn't be found;
#   THIRD-PARTY-NOTICES.txt and licenses\, saying what of the above is
#   whose, under which license, and where its source is.
#
# Run after building ui\dist and then `cargo build --release -p lantern-app`,
# with poppler installed as .github/actions/windows-deps does.
#
#   scripts\windows\package.ps1 -Name lantern-v0.9.0-x86_64-windows
param([Parameter(Mandatory)] [string] $Name)
$ErrorActionPreference = "Stop"

$pdftoppm = (Get-Command pdftoppm.exe).Source

if (Test-Path $Name) { Remove-Item -Recurse -Force $Name }
New-Item -ItemType Directory $Name | Out-Null
Copy-Item target\release\lantern.exe, README.md, CHANGELOG.md, LICENSE-MIT, LICENSE-APACHE, ui\src\lib\fonts\Inter-LICENSE.txt $Name
Copy-Item $pdftoppm, "$(Split-Path $pdftoppm)\*.dll" $Name

# What others' software in the folder is, its licenses, and where its
# source is. poppler is GPL: passing it on means passing its license and a
# way to its source along with it.
New-Item -ItemType Directory "$Name\licenses" | Out-Null
Copy-Item scripts\windows\licenses\*.txt "$Name\licenses"
# pdftoppm -v writes "pdftoppm version 26.09.0" to stderr.
$popplerVersion = ((cmd /c "`"$pdftoppm`" -v 2>&1") | Select-String 'version\s+(\S+)').Matches[0].Groups[1].Value
if (-not $popplerVersion) { throw "couldn't read poppler's version" }
# The notices were written for a download with GStreamer in it and poppler in
# a folder of its own. Until that file says otherwise, its GStreamer parts are
# taken out here; the check below fails if any are left.
$notices = (Get-Content -Raw scripts\windows\THIRD-PARTY-NOTICES.txt) `
  -replace "lantern only loads GStreamer's libraries and runs pdftoppm as a\s+separate program; neither is part of lantern's own code\.", "lantern only runs pdftoppm as a separate program; it is no part of lantern's own code." `
  -replace '(?s)GStreamer \{gstreamer\}.*?(?=poppler \{poppler\})', '' `
  -replace 'The folder poppler\\ \(pdftoppm\.exe and the libraries it needs\)\.', 'pdftoppm.exe and the *.dll files (the libraries it needs) beside lantern.exe.' `
  -replace '\{poppler\}', $popplerVersion
if ($notices -match 'GStreamer|poppler\\|[{}]') { throw "THIRD-PARTY-NOTICES.txt names something this download doesn't carry: '$($Matches[0])'" }
Set-Content -Encoding utf8 "$Name\THIRD-PARTY-NOTICES.txt" $notices

Compress-Archive -Path $Name -DestinationPath "$Name.zip" -Force
$hash = (Get-FileHash -Algorithm SHA256 "$Name.zip").Hash.ToLower()
"$hash  $Name.zip" | Out-File -Encoding ascii "$Name.zip.sha256"
"{0}: {1:N0} MB" -f "$Name.zip", ((Get-Item "$Name.zip").Length / 1MB)
