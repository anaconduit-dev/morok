import { PageHeader } from '@/components/common/PageHeader'
import { BlockSkeleton, ErrorState } from '@/components/common/States'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { useSettings } from '@/hooks/subscription'
import { GeneralTab } from './GeneralTab'
import { HeadersTab } from './HeadersTab'
import { PreviewTab } from './PreviewTab'
import { RulesTab } from './RulesTab'
import { TemplatesTab } from './TemplatesTab'

export function SubscriptionPage() {
  const settings = useSettings()

  return (
    <>
      <PageHeader
        title="Подписки"
        description="Что получают клиенты по ссылке /s/<токен>: брендинг, шаблоны конфигов, правила по User-Agent и заголовки."
      />
      {settings.isLoading ? (
        <BlockSkeleton className="h-64" />
      ) : settings.error ? (
        <ErrorState error={settings.error} onRetry={() => void settings.refetch()} />
      ) : settings.data ? (
        <Tabs defaultValue="general">
          <TabsList>
            <TabsTrigger value="general">Основное</TabsTrigger>
            <TabsTrigger value="templates">Шаблоны</TabsTrigger>
            <TabsTrigger value="rules">Правила User-Agent</TabsTrigger>
            <TabsTrigger value="headers">Заголовки</TabsTrigger>
            <TabsTrigger value="preview">Предпросмотр</TabsTrigger>
          </TabsList>
          {/* `key` re-initialises the forms when the server copy changes (after a save). */}
          <TabsContent value="general"><GeneralTab key={settings.data.updated_at} settings={settings.data} /></TabsContent>
          <TabsContent value="templates"><TemplatesTab key={settings.data.updated_at} settings={settings.data} /></TabsContent>
          <TabsContent value="rules"><RulesTab /></TabsContent>
          <TabsContent value="headers"><HeadersTab key={settings.data.updated_at} settings={settings.data} /></TabsContent>
          <TabsContent value="preview"><PreviewTab /></TabsContent>
        </Tabs>
      ) : null}
    </>
  )
}
