<script setup lang="ts">
import type { UnwrapRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { buildPowerBarLayout } from '@/lib/powerBar'

const power = usePower()
const { t } = useI18n()

const colors = [
  'bg-blue-500',
  'bg-blue-600',
  'bg-blue-700',
  'bg-blue-800',
  'bg-blue-900',
  'bg-blue-950',
]

const localeMap = computed(() => ({
  screen: t('status.screen_power'),
  heatpipe: t('status.heatpipe_power'),
  systemOther: t('status.system_other'),
  batteryIn: t('status.battery_in'),
  systemTotal: t('status.system_total'),
  powerLoss: t('status.power_loss'),
}))

interface BarData {
  parts: [string, {
    value: number
    left: number
    color: string
    locale: string
  }][]
  sum: number
}

const data = ref<BarData>()
const handle = watchEffect(() => {
  const { parts, offsets, sum } = buildPowerBarLayout({
    systemLoad: power.value.systemLoad,
    systemIn: power.value.systemIn,
    efficiencyLoss: power.value.efficiencyLoss,
    brightnessPower: power.value.brightnessPower,
    heatpipePower: power.value.heatpipePower,
    isCharging: power.value.isCharging,
    isExternalPower: power.value.isExternalPower,
    isRemote: power.value.isRemote,
  })

  data.value = {
    parts: Object.entries(parts)
      .map(([key, value]) => {
        const { left, rank } = offsets[key]
        return [
          key,
          {
            value,
            left: left / sum,
            color: colors[rank],
            locale: localeMap.value[key as keyof UnwrapRef<typeof localeMap>],
          },
        ]
      }),
    sum,
  }
})

const hovered = ref<string | null>(null)

watchEffect(() => {
  hovered.value
    ? handle.pause()
    : handle.resume()
})
</script>

<template>
  <!-- Charging: total = powerloss + screen + heatpipe + system other + battery in -->
  <!-- External idle: total = powerloss + screen + heatpipe + system other -->
  <!-- Battery: total = screen + heatpipe + system other -->
  <div
    v-if="data"
    class="relative h-3 overflow-hidden rounded flex transition-all duration-500"
    :class="[hovered ? '' : 'bg-blue-500']"
    @mouseleave="hovered = null"
  >
    <CommonTooltip
      v-for="[key, { value, left, color, locale }] in data.parts"
      :key="key"
      as-child
    >
      <template #popper>
        <span>{{ locale }}</span>
        <span class="ml-1 font-mono font-extrabold">{{ value.toFixed(1) }}w</span>
      </template>
      <div
        class="absolute top-0 bottom-0 transition-all duration-500"
        :class="[hovered && hovered !== key ? 'opacity-20' : 'opacity-100', color]"
        :style="{ width: `calc(${(value / data.sum) * 100}% + 1px)`, left: `${left * 100}%` }"
        @mouseover="hovered = key"
      />
    </CommonTooltip>
  </div>
</template>
