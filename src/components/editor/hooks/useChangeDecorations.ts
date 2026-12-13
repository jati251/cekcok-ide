import { useEffect, useRef, useState } from 'react'
import { FileNode } from '@/store/useIDEStore'
import { safeInvoke } from '@/utils/tauriBridge'
import { computeLineDiff } from '@/utils/lineDiff'

export const useChangeDecorations = (
  editorInstanceRef: React.MutableRefObject<any>,
  activeFile: FileNode | null,
  currentDir: string | null
) => {
  const [baseContent, setBaseContent] = useState<string | null>(null)
  const decorationsCollectionRef = useRef<any>(null)
  const decorationsEditorRef = useRef<any>(null)
  const currentPathRef = useRef<string | null>(null)
  const activeContentRef = useRef<string | undefined>(activeFile?.content)

  useEffect(() => {
    activeContentRef.current = activeFile?.content
  }, [activeFile?.content])

  const activeFilePath = activeFile?.path
  const activeFileIsDiff = activeFile?.isDiff
  const activeFileOriginalContent = activeFile?.originalContent

  // 1. Fetch Git baseline content or file initial state when active file changes
  useEffect(() => {
    if (!activeFilePath || activeFileIsDiff) {
      setBaseContent(null)
      currentPathRef.current = null
      return
    }

    if (activeFilePath.startsWith('settings://') || activeFilePath.startsWith('welcome://')) {
      setBaseContent(null)
      currentPathRef.current = null
      return
    }

    let isMounted = true
    currentPathRef.current = activeFilePath

    const fetchBaseline = async () => {
      if (activeFileOriginalContent !== undefined && activeFileOriginalContent !== null) {
        if (isMounted) setBaseContent(activeFileOriginalContent)
        return
      }

      if (currentDir) {
        try {
          const diffData = await safeInvoke<{
            original_content: string
            modified_content: string
          }>('git_get_file_diff', {
            cwd: currentDir,
            file: activeFilePath,
            staged: false,
          })

          if (isMounted && currentPathRef.current === activeFilePath) {
            if (diffData?.original_content !== undefined) {
              setBaseContent(diffData.original_content)
              return
            }
          }
        } catch {
          // Non-git file or git call failed
        }
      }

      // Fallback: Use initial loaded content as baseline
      if (isMounted && currentPathRef.current === activeFilePath) {
        setBaseContent(activeContentRef.current ?? '')
      }
    }

    fetchBaseline()

    return () => {
      isMounted = false
    }
  }, [activeFilePath, activeFileIsDiff, activeFileOriginalContent, currentDir])

  // Clear decorations on unmount
  useEffect(() => {
    return () => {
      decorationsCollectionRef.current?.clear()
      decorationsCollectionRef.current = null
      decorationsEditorRef.current = null
    }
  }, [])

  // 2. Compute and apply Monaco change decorations in gutter and scrollbar overview ruler
  const activeContent = activeFile?.content
  useEffect(() => {
    const editor = editorInstanceRef.current
    if (!editor || !activeFilePath || baseContent === null) {
      decorationsCollectionRef.current?.clear()
      return
    }

    const monaco = (window as any).monaco
    if (!monaco) return

    // Debounce computation of diff decorations so typing does not freeze the UI thread
    const timer = setTimeout(() => {
      const currentEditor = editorInstanceRef.current
      if (!currentEditor) return

      const currentContent = activeContent ?? ''
      const lineChanges = computeLineDiff(baseContent, currentContent)

      const newDecorations: any[] = []

      for (const change of lineChanges) {
        if (change.type === 'added') {
          newDecorations.push({
            range: new monaco.Range(change.startLine, 1, change.endLine, 1),
            options: {
              isWholeLine: true,
              linesDecorationsClassName: 'git-gutter-added',
              overviewRuler: {
                color: 'rgba(34, 197, 94, 0.9)',
                position: monaco.editor.OverviewRulerLane.Right,
              },
              minimap: {
                color: 'rgba(34, 197, 94, 0.9)',
                position: monaco.editor.MinimapPosition.Inline,
              },
            },
          })
        } else if (change.type === 'modified') {
          newDecorations.push({
            range: new monaco.Range(change.startLine, 1, change.endLine, 1),
            options: {
              isWholeLine: true,
              linesDecorationsClassName: 'git-gutter-modified',
              overviewRuler: {
                color: 'rgba(59, 130, 246, 0.9)',
                position: monaco.editor.OverviewRulerLane.Right,
              },
              minimap: {
                color: 'rgba(59, 130, 246, 0.9)',
                position: monaco.editor.MinimapPosition.Inline,
              },
            },
          })
        } else if (change.type === 'deleted') {
          const lineCount = currentEditor.getModel()?.getLineCount() || 1
          const targetLine = Math.max(1, Math.min(change.startLine, lineCount))
          newDecorations.push({
            range: new monaco.Range(targetLine, 1, targetLine, 1),
            options: {
              isWholeLine: true,
              linesDecorationsClassName: 'git-gutter-deleted',
              overviewRuler: {
                color: 'rgba(239, 68, 68, 0.9)',
                position: monaco.editor.OverviewRulerLane.Right,
              },
              minimap: {
                color: 'rgba(239, 68, 68, 0.9)',
                position: monaco.editor.MinimapPosition.Inline,
              },
            },
          })
        }
      }

      if (!decorationsCollectionRef.current || decorationsEditorRef.current !== currentEditor) {
        decorationsCollectionRef.current = currentEditor.createDecorationsCollection(newDecorations)
        decorationsEditorRef.current = currentEditor
      } else {
        decorationsCollectionRef.current.set(newDecorations)
      }
    }, 350)

    return () => {
      clearTimeout(timer)
    }
  }, [activeContent, activeFilePath, baseContent, editorInstanceRef])
}
