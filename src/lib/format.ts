import type { FormatDistanceToken, Locale } from 'date-fns'
import type { useI18n } from 'vue-i18n'
import { enUS } from 'date-fns/locale'

export function formatChargingDuration(seconds: number, t: ReturnType<typeof useI18n>['t']) {
  const safeSeconds = Number.isFinite(seconds) && seconds > 0
    ? Math.floor(seconds)
    : 0
  const totalMinutes = Math.floor(safeSeconds / 60)
  const hours = Math.floor(totalMinutes / 60)
  const minutes = totalMinutes % 60
  return hours > 0
    ? `${hours}${t('time.hour', hours)} ${minutes}${t('time.minute', minutes)}`
    : `${minutes}${t('time.minute', minutes)}`
}

export const shortEnDistanceLocale: Locale = {
  ...enUS,
  formatDistance: (token, count, options) => {
    const shortUnits: Record<FormatDistanceToken, string> = {
      lessThanXSeconds: `less than${count}s`,
      lessThanXMinutes: `less than ${count}m`,
      halfAMinute: 'half a min',
      aboutXHours: `~${count}hour`,
      aboutXMonths: `~${count}mon`,
      aboutXYears: `~${count}year`,
      aboutXWeeks: `~${count}w`,
      almostXYears: `~${count}y`,
      xWeeks: `${count}week`,
      xSeconds: `${count}sec`,
      xMinutes: `${count}mins`,
      xHours: `${count}hours`,
      xDays: `${count}days`,
      xMonths: `${count}mon`,
      xYears: `${count}years`,
      overXYears: `>${count}years`,
    }
    return `${shortUnits[token]} ${options?.addSuffix ? 'ago' : ''}`
  },
}
