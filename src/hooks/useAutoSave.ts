import { useRef, useCallback, useEffect } from 'react'
import { useIDEStore } from '../store/useIDEStore'

export const useAutoSave = () => {
  const autoSave = useIDEStore((s) => s.settings.autoSave)
  const saveFile = useIDEStore((s) => s.saveFile)
  const timersRef = useRef<Map<string, ReturnType<typeof setTimeout>>>(new Map())

  const triggerAutoSave = useCallback(
    (path: string) => {
      if (autoSave === 'afterDelay') {
        const existing = timersRef.current.get(path)
        if (existing) clearTimeout(existing)

        const timer = setTimeout(() => {
          saveFile(path)
          timersRef.current.delete(path)
        }, 1000)

        timersRef.current.set(path, timer)
      }
    },
    [autoSave, saveFile]
  )

  useEffect(() => {
    const currentTimers = timersRef.current
    return () => {
      currentTimers.forEach((timer) => clearTimeout(timer))
      currentTimers.clear()
    }
  }, [])

  return { triggerAutoSave }
}
