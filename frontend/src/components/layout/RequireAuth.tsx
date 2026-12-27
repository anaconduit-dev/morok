import { Navigate, Outlet, useLocation } from 'react-router-dom'
import { ApiError } from '@/api/client'
import { BlockSkeleton, ErrorState } from '@/components/common/States'
import { useMe } from '@/hooks/useAuth'

export function RequireAuth() {
  const me = useMe()
  const location = useLocation()

  if (me.isLoading) {
    return (
      <div className="mx-auto max-w-5xl p-8">
        <BlockSkeleton className="h-48" />
      </div>
    )
  }
  if (me.error instanceof ApiError && me.error.status === 401) {
    return <Navigate to="/login" replace state={{ from: location.pathname }} />
  }
  if (me.error) {
    return (
      <div className="mx-auto max-w-lg p-8">
        <ErrorState error={me.error} onRetry={() => void me.refetch()} />
      </div>
    )
  }
  return <Outlet />
}
