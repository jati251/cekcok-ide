import { useCallback, useRef, useEffect } from 'react'
import { registerMonacoThemes } from '@/utils/themes'
import { registerMonacoJavaProviders } from '@/utils/monacoJava'
import { useIDEStore, FileNode } from '@/store/useIDEStore'
import { DiagnosticItem } from '@/types/panel'

interface Disposable {
  dispose: () => void
}

export const useMonacoSetup = (
  activeFile: FileNode | null,
  editorInstanceRef: React.MutableRefObject<any>,
  onBeforeSave?: () => void
) => {
  const activeFileRef = useRef(activeFile)
  const onBeforeSaveRef = useRef(onBeforeSave)
  const disposablesRef = useRef<Disposable[]>([])

  useEffect(() => {
    activeFileRef.current = activeFile
  }, [activeFile])

  useEffect(() => {
    onBeforeSaveRef.current = onBeforeSave
  }, [onBeforeSave])

  useEffect(() => {
    return () => {
      for (const d of disposablesRef.current) {
        d.dispose()
      }
      disposablesRef.current = []
    }
  }, [])

  const handleEditorMount = useCallback((editor: any, monaco: any) => {
    // Clean up any previous listeners if remounted
    for (const d of disposablesRef.current) {
      d.dispose()
    }
    disposablesRef.current = []

    editorInstanceRef.current = editor
    registerMonacoThemes(monaco)
    registerMonacoJavaProviders(monaco)

    // Sync cursor position & text selection with StatusBar in real-time
    const broadcastCursor = () => {
      const position = editor.getPosition()
      const selection = editor.getSelection()
      let selectedCount = 0
      if (selection && !selection.isEmpty()) {
        const model = editor.getModel()
        if (model) {
          selectedCount = model.getValueInRange(selection).length
        }
      }
      window.dispatchEvent(
        new CustomEvent('editor-cursor-change', {
          detail: {
            line: position?.lineNumber || 1,
            col: position?.column || 1,
            selectedCount,
          },
        })
      )
    }

    const posDisp = editor.onDidChangeCursorPosition(broadcastCursor)
    const selDisp = editor.onDidChangeCursorSelection(broadcastCursor)
    if (posDisp) disposablesRef.current.push(posDisp)
    if (selDisp) disposablesRef.current.push(selDisp)
    broadcastCursor()

    // Configure TypeScript to support React/JSX and suppress false-positive missing module errors
    if (monaco.languages.typescript?.typescriptDefaults) {
      monaco.languages.typescript.typescriptDefaults.setCompilerOptions({
        target: monaco.languages.typescript.ScriptTarget.Latest,
        allowNonTsExtensions: true,
        moduleResolution: monaco.languages.typescript.ModuleResolutionKind.NodeJs,
        module: monaco.languages.typescript.ModuleKind.CommonJS,
        noEmit: true,
        esModuleInterop: true,
        jsx: monaco.languages.typescript.JsxEmit.React,
        reactNamespace: 'React',
        allowJs: true,
        typeRoots: ['node_modules/@types'],
      })

      monaco.languages.typescript.typescriptDefaults.setDiagnosticsOptions({
        noSemanticValidation: true,
        noSyntaxValidation: false,
      })
    }

    // Sync Monaco real-time error & warning markers with Problems panel and Status Bar
    if (monaco.editor?.onDidChangeMarkers) {
      const markerDisp = monaco.editor.onDidChangeMarkers(() => {
        const allMarkers = monaco.editor.getModelMarkers({})
        const items: DiagnosticItem[] = allMarkers.map((m: any) => ({
          id: `${m.resource.toString()}-${m.startLineNumber}-${m.startColumn}-${m.message}`,
          file: m.resource.path || m.resource.fsPath || m.resource.toString(),
          message: m.message,
          severity: m.severity === 8 ? 'error' : m.severity === 4 ? 'warning' : 'info',
          line: m.startLineNumber,
          col: m.startColumn,
          source: m.source || 'monaco',
        }))
        useIDEStore.getState().setDiagnostics(items)
      })
      if (markerDisp) disposablesRef.current.push(markerDisp)
    }

    editor.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => {
      onBeforeSaveRef.current?.()
      if (activeFileRef.current) {
        useIDEStore.getState().saveFile(activeFileRef.current.path)
      }
    })
  }, [editorInstanceRef])

  return { handleEditorMount }
}
