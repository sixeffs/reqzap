; Asks about the saved requests at the end of the uninstaller. The template removes the app, and its
; settings and modules if the person ticked that box. It never touches the saved requests.
;
; They are the person's own files, so they stay unless the answer is Yes: No is the default button,
; and an update, or an uninstall that shows no windows, keeps them without asking. A Yes moves only
; the collections to the Recycle Bin, so it can be undone. A chosen folder can hold other files too,
; and those stay. A folder chosen with REQZAP_LIBRARY is left alone.

; Where the saved requests are, or nothing if that can't be told.
Var SavedRequests

; Longer paths can't go to the Recycle Bin, and the text of an installer ends at 1023.
!define SAVED_REQUESTS_LONGEST 1000

!macro NSIS_HOOK_PREUNINSTALL
  ; The same folder as in the app, also when Documents has been moved, such as into OneDrive. The app
  ; writes down another folder if the person chose one. Read now, because the template may delete it.
  SetShellVarContext current
  StrCpy $SavedRequests ""
  ${If} ${FileExists} "$APPDATA\${BUNDLEID}\library-folder.txt"
    ClearErrors
    FileOpen $0 "$APPDATA\${BUNDLEID}\library-folder.txt" r
    ${IfNot} ${Errors}
      FileReadUTF16LE $0 $1
      FileClose $0
      ; Only a full path, such as D:\Work or \\server\share, and not one that was cut off.
      StrLen $2 $1
      StrCpy $3 $1 2 1
      StrCpy $4 $1 2
      ${If} $2 < ${SAVED_REQUESTS_LONGEST}
        ${If} $3 == ":\"
        ${OrIf} $4 == "\\"
          StrCpy $SavedRequests $1
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${ElseIf} $DOCUMENTS != ""
    StrCpy $SavedRequests "$DOCUMENTS\${PRODUCTNAME}"
  ${EndIf}
!macroend

; Goes through the collections in $SavedRequests: the folders in it that have an opencollection.yml.
; Counts them in $0. If $1 is an address, it also writes their paths there, each ending with a zero.
; A folder or drive that can't be reached has none.
!macro FIND_COLLECTIONS
  StrCpy $0 0
  StrCpy $2 $1
  ClearErrors
  FindFirst $3 $4 "$SavedRequests\*.*"
  ${DoUntil} ${Errors}
    ${If} $4 != "."
    ${AndIf} $4 != ".."
    ${AndIf} ${FileExists} "$SavedRequests\$4\opencollection.yml"
      IntOp $0 $0 + 1
      ${If} $1 <> 0
        StrCpy $5 "$SavedRequests\$4"
        System::Call 'kernel32::lstrcpyW(p r2, w r5)'
        StrLen $5 $5
        IntOp $5 $5 + 1
        IntOp $5 $5 * 2
        IntOp $2 $2 + $5
      ${EndIf}
    ${EndIf}
    ClearErrors
    FindNext $3 $4
  ${Loop}
  FindClose $3
  ClearErrors
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; The template has just deleted the encrypted secrets with the rest of the app's data. Their key is
  ; in Windows Credential Manager (type 1, generic). Most people never turned them on and have none.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ; The window's web view can hold on to its files for a moment after the app has closed, and the
    ; template tries only once. This tries again for up to ten seconds.
    SetShellVarContext current
    ${ForEach} $0 1 20 + 1
      ${IfNot} ${FileExists} "$LOCALAPPDATA\${BUNDLEID}\*.*"
      ${AndIfNot} ${FileExists} "$APPDATA\${BUNDLEID}\*.*"
        ${ExitFor}
      ${EndIf}
      Sleep 500
      RMDir /r "$LOCALAPPDATA\${BUNDLEID}"
      RMDir /r "$APPDATA\${BUNDLEID}"
    ${Next}

    System::Call 'advapi32::CredDeleteW(w "${PRODUCTNAME} saved secrets", i 1, i 0)'
  ${EndIf}

  ${IfNot} ${Silent}
  ${AndIf} $PassiveMode <> 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} $SavedRequests != ""
    SetShellVarContext current
    ; Goes only if it is empty.
    ${If} $SavedRequests == "$DOCUMENTS\${PRODUCTNAME}"
      RMDir "$SavedRequests"
    ${EndIf}

    StrCpy $1 0
    !insertmacro FIND_COLLECTIONS
    ${If} $0 > 0
      MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Your saved requests are still on this computer, in:$\r$\n$SavedRequests$\r$\n$\r$\nDo you want to delete them too? This moves your collections to the Recycle Bin. Any other files in that folder stay.$\r$\n$\r$\nChoose No if you may use ${PRODUCTNAME} again." /SD IDNO IDNO keep_saved_requests

      ; Room for one more collection than before, in case one was added. The memory starts as zeros,
      ; and the list ends with an empty name.
      IntOp $6 $0 + 1
      IntOp $7 $6 * 2048
      System::Call 'kernel32::GlobalAlloc(i 0x40, p r7) p.r1'
      ${If} $1 <> 0
        StrCpy $8 $1
        !insertmacro FIND_COLLECTIONS
        ${If} $0 > 0
        ${AndIf} $0 < $6
          ; FO_DELETE, with FOF_ALLOWUNDO, FOF_NOCONFIRMATION, and FOF_WANTNUKEWARNING so that Windows
          ; asks again if something can't go to the Recycle Bin.
          System::Call '*(p $HWNDPARENT, i 3, p r8, p 0, &i2 0x4050, i 0, p 0, p 0) p.r9'
          System::Call 'shell32::SHFileOperationW(p r9) i.r7'
          System::Free $9
        ${EndIf}
        System::Call 'kernel32::GlobalFree(p r8)'
      ${EndIf}

      StrCpy $1 0
      !insertmacro FIND_COLLECTIONS
      ${If} $0 > 0
        MessageBox MB_OK|MB_ICONEXCLAMATION "Your saved requests were not all deleted. What is left is in:$\r$\n$SavedRequests" /SD IDOK
      ${Else}
        ; Goes only if nothing else is in it. A drive, or a folder of Windows itself, always stays.
        StrLen $5 $SavedRequests
        ${If} $5 > 3
        ${AndIf} $SavedRequests != $DOCUMENTS
        ${AndIf} $SavedRequests != $DESKTOP
        ${AndIf} $SavedRequests != $PROFILE
          RMDir "$SavedRequests"
        ${EndIf}
      ${EndIf}
      keep_saved_requests:
    ${EndIf}
  ${EndIf}
!macroend
