@echo off
rem Makes out\GameManager.exe. Needs the .NET 10 SDK.
dotnet publish "%~dp0src\GameManager.App" -c Release -r win-x64 -o "%~dp0out"
