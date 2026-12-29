import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { BrowserRouter } from 'react-router-dom'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { App } from './App'
import { ApiError, setUnauthorizedHandler } from '@/api/client'
import { ConfirmProvider } from '@/hooks/useConfirm'
import { BASE_PATH } from '@/lib/basePath'
import { ToastProvider } from '@/hooks/useToast'
import { applyInitialTheme } from '@/hooks/useTheme'
import './index.css'

applyInitialTheme()

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      // 4xx answers are final; only network / 5xx errors are retried.
      retry: (count, error) => !(error instanceof ApiError && error.status < 500) && count < 2,
      refetchOnWindowFocus: false,
      staleTime: 5_000,
    },
  },
})

// Session expired in another tab / cookie cleared: go back to the login page.
setUnauthorizedHandler(() => {
  if (window.location.pathname !== `${BASE_PATH}/login`) window.location.assign(`${BASE_PATH}/login`)
})

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <BrowserRouter basename={BASE_PATH || undefined}>
        <ToastProvider>
          <ConfirmProvider>
            <App />
          </ConfirmProvider>
        </ToastProvider>
      </BrowserRouter>
    </QueryClientProvider>
  </StrictMode>,
)
