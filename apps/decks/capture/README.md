# What we found in C:\Program Files\Native Instruments\Traktor Pro 4\Traktor Pro 4.exe

Traktor Pro 4.exe is a program for Windows, built for x86_64 (64-bit). Its internal names were removed (stripped), so most functions will have generated names.

Evidence ev_8961333587ef98931831524d5860f5d79088defc93dc9109ca49b31d94c89ab8.

```json
{
  "architecture": "x86_64",
  "bits": 64,
  "dotnet_arch": null,
  "entry_point": "0x142a0fb08",
  "format": "pe",
  "format_name": "PE (Windows)",
  "kind": "executable",
  "libraries": [
    "ADVAPI32.dll",
    "AUTHZ.dll",
    "AVRT.dll",
    "COMDLG32.dll",
    "CONCRT140.dll",
    "CRYPT32.dll",
    "DDRAW.dll",
    "DWrite.dll",
    "GDI32.dll",
    "HID.DLL",
    "IMM32.dll",
    "IPHLPAPI.DLL",
    "KERNEL32.dll",
    "MFPlat.DLL",
    "MFReadWrite.dll",
    "MSVCP140.dll",
    "MSVCP140_1.dll",
    "MSVCP140_2.dll",
    "NETAPI32.dll",
    "ODBC32.dll",
    "OLEAUT32.dll",
    "POWRPROF.dll",
    "PROPSYS.dll",
    "SETUPAPI.dll",
    "SHELL32.dll",
    "SHLWAPI.dll",
    "Secur32.dll",
    "USER32.dll",
    "USERENV.dll",
    "UxTheme.dll",
    "VCRUNTIME140.dll",
    "VCRUNTIME140_1.dll"
  ],
  "next_steps": [
    {
      "tool": "core_overview_show",
      "why": "a one-page summary: sections, imports, counts"
    },
    {
      "tool": "native_functions_list",
      "why": "every function we found"
    },
    {
      "tool": "native_strings_find",
      "why": "find text the program shows or uses"
    },
    {
      "tool": "native_function_study",
      "why": "a full dossier on one function (start with main or the entry point)"
    },
    {
      "tool": "core_feature_find",
      "why": "follow a word you see in the app to the code behind it"
    },
    {
      "tool": "native_pe_resources_list",
      "why": "icons, version information and the manifest"
    }
  ],
  "operating_system": "Windows",
  "plain_english": "Traktor Pro 4.exe is a program for Windows, built for x86_64 (64-bit). Its internal names were removed (stripped), so most functions will have generated names.",
  "recommended_toolsets": [
    "core",
    "native",
    "formats"
  ],
  "stripped": true,
  "symbol_table_stripped": true,
  "toolchain_hints": [
    {
      "category": "compiler",
      "evidence": "Rich header",
      "id": "msvc",
      "label": "Microsoft Visual C++ toolchain",
      "strength": "strong"
    }
  ]
}
```

## Ghidra

Deep mode: Ghidra has analysed C:\Program Files\Native Instruments\Traktor Pro 4\Traktor Pro 4.exe (46 min), so decompiling it is quick.
