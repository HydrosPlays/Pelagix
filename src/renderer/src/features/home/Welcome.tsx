import { useLayoutEffect, useRef, type ReactNode } from 'react'
import { Link } from 'wouter'
import { BallIcon, GameIcon, Sprite } from '@renderer/components/pokemon'
import { Icon, Kbd, TextField } from '@renderer/components/ui'
import { matchRulePreset, useCollection } from '@renderer/domain/slots'
import { TRAINER_NAME_MAX, useTrainerName } from '@renderer/features/settings/useTrainerName'
import { rich, useT } from '@renderer/i18n'
import { enterStagger } from '@renderer/lib/anim'
import { navigate, paths } from '@renderer/shell/router'
import { useUiStore } from '@renderer/store/ui'

const isMac = typeof navigator !== 'undefined' && /mac/i.test(navigator.platform)

/** The three starters, the first Pokémon most people ever look up. */
const STEP_ONE_SPECIES = [1, 4, 7] as const
const STEP_TWO_GAMES = ['red', 'heartgold', 'x', 'legendsarceus', 'scarlet'] as const
const STEP_THREE_BALLS = [4, 3, 2, 15] as const

function Step({ number, title, children, art }: { number: number; title: string; children: ReactNode; art: ReactNode }) {
  const t = useT()
  return (
    <li className="hud-panel dh-step">
      <div className="dh-step__art" aria-hidden="true">
        {art}
      </div>
      <span className="dh-step__number" aria-hidden="true">
        {String(number).padStart(2, '0')}
      </span>
      <h3 className="dh-step__title">
        <span className="u-sr-only">{t('home.welcome.step.number', { number: String(number) })} </span>
        {title}
      </h3>
      <p className="dh-step__body">{children}</p>
    </li>
  )
}

/** First run: nothing is logged yet, so Home explains the idea instead of showing empty charts. */
export function Welcome() {
  const copyRef = useRef<HTMLDivElement>(null)
  const stepsRef = useRef<HTMLOListElement>(null)
  const trainer = useTrainerName()
  const { totals, rules } = useCollection()
  const preset = matchRulePreset(rules)
  const name = trainer.stored
  const t = useT()

  useLayoutEffect(() => {
    enterStagger(copyRef.current?.children, { delay: 80, step: 70, y: 10 })
    enterStagger(stepsRef.current?.children, { delay: 320, step: 90, y: 16 })
  }, [])

  return (
    <div className="page dh-welcome">
      <section className="dh-welcome__intro" aria-labelledby="home-title">
        <div ref={copyRef} className="dh-welcome__copy">
          <div className="hud-hd">
            <span className="hud-hd__title">{name === '' ? t('home.welcome.eyebrow') : t('home.welcome.eyebrowNamed', { name })}</span>
          </div>
          <h1 id="home-title" className="dh-h1 dh-welcome__title">
            {t('home.welcome.title')}
          </h1>
          <p className="dh-welcome__lead">{t('home.welcome.lead')}</p>
          <div className="dh-welcome__name">
            <TextField
              label={t('home.welcome.name.label')}
              placeholder={t('home.welcome.name.placeholder')}
              icon="user"
              value={trainer.value}
              onChange={trainer.onChange}
              maxLength={TRAINER_NAME_MAX}
              optional
              hint={name === '' ? t('home.welcome.name.hint') : t('home.welcome.name.saved', { name })}
            />
          </div>
          <div className="dh-actions">
            <button type="button" className="hud-btn hud-btn--go" onClick={() => navigate(paths.dex())}>
              <Icon name="dex" size={16} />
              {t('home.action.browse')}
              <Icon name="arrow-right" size={14} />
            </button>
            <button type="button" className="hud-btn" aria-keyshortcuts="Control+K" onClick={() => useUiStore.getState().setCommandPalette(true)}>
              <Icon name="search" size={16} />
              {t('home.welcome.find')}
              <Kbd keys={[isMac ? '⌘' : 'Ctrl', 'K']} className="dh-welcome__kbd" />
            </button>
          </div>
        </div>
      </section>

      <section className="dh-sec" aria-labelledby="home-steps-title">
        <header className="hud-hd">
          <h2 id="home-steps-title" className="hud-hd__title">
            {t('home.welcome.steps.title')}
          </h2>
        </header>
        <ol ref={stepsRef} className="dh-steps">
          <Step
            number={1}
            title={t('home.welcome.step.find.title')}
            art={
              <span className="dh-step__sprites">
                {STEP_ONE_SPECIES.map((id) => (
                  <Sprite key={id} species={id} size={64} />
                ))}
              </span>
            }
          >
            {t('home.welcome.step.find.text')}
          </Step>
          <Step
            number={2}
            title={t('home.welcome.step.pick.title')}
            art={
              <span className="dh-step__games">
                {STEP_TWO_GAMES.map((id) => (
                  <GameIcon key={id} game={id} size={40} tooltip={false} alt="" />
                ))}
              </span>
            }
          >
            {t('home.welcome.step.pick.text')}
          </Step>
          <Step
            number={3}
            title={t('home.welcome.step.log.title')}
            art={
              <span className="dh-step__balls">
                {STEP_THREE_BALLS.map((id) => (
                  <BallIcon key={id} ball={id} size={34} label="" />
                ))}
                <span className="dh-step__check">
                  <Icon name="check" size={18} strokeWidth={2.6} />
                </span>
              </span>
            }
          >
            {t('home.welcome.step.log.text')}
          </Step>
        </ol>
        <p className="dh-welcome__foot">
          {rich(`home.welcome.foot.${preset ?? 'custom'}`, { b: (c) => <b>{c}</b> }, { count: totals.slots })} <Link href={paths.settings()}>{t('home.welcome.foot.link')}</Link>
        </p>
      </section>
    </div>
  )
}
