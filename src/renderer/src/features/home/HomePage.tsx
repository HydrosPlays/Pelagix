import { useLayoutEffect, useRef } from 'react'
import { ErrorBoundary } from '@renderer/components/ui'
import { useProgress } from '@renderer/domain/progress'
import { useCollection } from '@renderer/domain/slots'
import AchievementsSummaryCard from '@renderer/features/achievements/AchievementsSummaryCard'
import { useT } from '@renderer/i18n'
import { enterStagger } from '@renderer/lib/anim'
import { paths } from '@renderer/shell/router'
import { useEntries, useSettings } from '@renderer/store/save'
import { BoxesSection, HuntSection, ProgressSection, StatusSection } from './dashboard'
import { ActivityPanel, BallsPanel, GamesPanel, GenerationPanel, RecentPanel, TypesPanel } from './panels'
import { HudSection, MoreLink } from './parts'
import { Welcome } from './Welcome'
import './HomePage.css'

/** Where the user stands and what to do next, in two columns of the holo screen. */
function Dashboard() {
  const collection = useCollection()
  const progress = useProgress()
  const settings = useSettings()
  const rootRef = useRef<HTMLDivElement>(null)
  const t = useT()

  useLayoutEffect(() => {
    const columns = rootRef.current?.querySelectorAll('.dh-col')
    columns?.forEach((column, i) => enterStagger(Array.from(column.children).slice(0, 3), { delay: 60 + i * 90, step: 70, y: 10 }))
  }, [])

  return (
    <div ref={rootRef} className="page dh">
      <div className="dh-col">
        <ProgressSection progress={progress} trainerName={settings.trainerName} collection={collection} />
        <BoxesSection collection={collection} />
        <GenerationPanel progress={progress} />
        <ActivityPanel progress={progress} />
        <TypesPanel progress={progress} />
        <BallsPanel progress={progress} />
      </div>
      <div className="dh-col">
        <StatusSection progress={progress} />
        <HuntSection progress={progress} missing={collection.totals.slots - collection.totals.caught} />
        <RecentPanel progress={progress} />
        <GamesPanel progress={progress} />
        <HudSection id="dh-achievements" className="dh-achievements" title={t('home.achievements.title')} aside={<MoreLink href={paths.achievements()}>{t('achievements.summary.viewAll')}</MoreLink>}>
          {/* Built by the achievements feature: if it ever fails, the rest of the dashboard stays up. */}
          <ErrorBoundary fallback={() => <p className="home-note">{t('home.achievements.failed')}</p>}>
            <AchievementsSummaryCard bare />
          </ErrorBoundary>
        </HudSection>
      </div>
    </div>
  )
}

/** Home: the dashboard, or a welcome while nothing has been logged yet. */
export default function HomePage() {
  const hasEntries = useEntries().length > 0
  return hasEntries ? <Dashboard /> : <Welcome />
}
