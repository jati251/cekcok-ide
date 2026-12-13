import { useEffect } from 'react'
import { listen } from '@tauri-apps/api/event'
import { useIDEStore } from '../store/useIDEStore'

export const useNativeMenu = () => {
  useEffect(() => {
    let isCancelled = false
    let unlistenFn: (() => void) | undefined

    listen<string>('menu-action', (event) => {
      const action = event.payload
      const state = useIDEStore.getState()
      switch (action) {
        case 'save':
          window.dispatchEvent(new CustomEvent('workspace-save'))
          state.saveActiveFile()
          break
        case 'settings':
          state.openSettingsTab()
          break
        case 'welcome':
          state.openWelcomeTab()
          break
        case 'command_palette':
          state.setCommandPaletteOpen(true)
          break
        case 'toggle_sidebar':
          state.toggleSidebar()
          break
        case 'toggle_terminal':
          state.toggleTerminal()
          break
        case 'toggle_split':
          state.toggleSplitEditor()
          break
        case 'zoom_in':
          state.setZoomLevel((z) => Math.min(z + 0.1, 2.0))
          break
        case 'zoom_out':
          state.setZoomLevel((z) => Math.max(z - 0.1, 0.5))
          break
        case 'zoom_reset':
          state.setZoomLevel(1.0)
          break
        case 'search_everywhere':
          state.setSearchEverywhereOpen(true)
          break
        case 'toggle_word_wrap': {
          const currentWrap = state.settings.wordWrap
          state.updateSettings({ wordWrap: currentWrap === 'on' ? 'off' : 'on' })
          break
        }
        case 'new_file':
          state.setActiveSidebarTab('explorer')
          state.setSidebarOpen(true)
          window.dispatchEvent(new CustomEvent('trigger-new-file'))
          break
        case 'new_folder':
          state.setActiveSidebarTab('explorer')
          state.setSidebarOpen(true)
          window.dispatchEvent(new CustomEvent('trigger-new-folder'))
          break
        case 'format_document':
          window.dispatchEvent(new CustomEvent('editor-format-document'))
          break
      }
    }).then((unlisten) => {
      if (isCancelled) {
        unlisten()
      } else {
        unlistenFn = unlisten
      }
    })

    return () => {
      isCancelled = true
      unlistenFn?.()
    }
  }, [])
}
