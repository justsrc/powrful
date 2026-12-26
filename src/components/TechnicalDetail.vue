<script setup lang="ts">
import { Battery, CloudLightning, Cpu, Thermometer } from 'lucide-vue-next'

const power = usePower()

const hasMaxCapacity = computed(() => Number.isFinite(power.value.maxCapacity) && power.value.maxCapacity > 0)
const batteryHealth = computed(() => {
  const designCapacity = power.value.designCapacity
  if (!hasMaxCapacity.value || designCapacity == null || !Number.isFinite(designCapacity) || designCapacity <= 0)
    return '—'

  return `${Math.min(power.value.maxCapacity / designCapacity * 100, 100).toFixed(1)}%`
})
const currentCapacity = computed(() => {
  const capacity = power.value.currentCapacity
  if (capacity == null || !Number.isFinite(capacity) || capacity < 0)
    return '—'

  return `${capacity}mAh`
})
</script>

<template>
  <div class="flex-1 grid gap-4 grid-cols-4">
    <Card>
      <CardHeader class="flex flex-row items-center justify-between space-y-0 pb-2">
        <CardTitle class="text-sm font-medium">
          {{ $t('temperature') }}
        </CardTitle>
        <Thermometer class="h-4 w-4 text-muted-foreground" />
      </CardHeader>
      <CardContent>
        <div v-if="!power.isLoading" class="text-2xl font-bold">
          {{ Number.isFinite(power.temperature) && (hasMaxCapacity || power.temperature !== 0) ? `${power.temperature.toFixed(1)}°C` : '—' }}
        </div>
        <Skeleton v-else class="w-12 h-8" />
        <p class="text-xs text-muted-foreground">
          {{ $t('temperature_desc') }}
        </p>
      </CardContent>
    </Card>
    <Card>
      <CardHeader class="flex flex-row items-center justify-between space-y-0 pb-2">
        <CardTitle class="text-sm font-medium">
          {{ $t('battery_health') }}
        </CardTitle>
        <Battery class="h-4 w-4 text-muted-foreground" />
      </CardHeader>
      <CardContent>
        <div v-if="!power.isLoading" class="text-2xl font-bold">
          {{ batteryHealth }}
        </div>
        <Skeleton v-else class="w-12 h-8" />
        <p class="text-xs text-muted-foreground">
          {{ $t('battery_health_desc') }}
        </p>
      </CardContent>
    </Card>
    <Card>
      <CardHeader class="flex flex-row items-center justify-between space-y-0 pb-2">
        <CardTitle class="text-sm font-medium">
          {{ $t('cycle_count') }}
        </CardTitle>
        <Cpu class="h-4 w-4 text-muted-foreground" />
      </CardHeader>
      <CardContent>
        <div v-if="!power.isLoading" class="text-2xl font-bold">
          {{ hasMaxCapacity && Number.isFinite(power.cycleCount) ? `${power.cycleCount} ${$t('times')}` : '—' }}
        </div>
        <Skeleton v-else class="w-12 h-8" />
        <p class="text-xs text-muted-foreground">
          {{ $t('cycle_count_desc') }}
        </p>
      </CardContent>
    </Card>
    <Card>
      <CardHeader class="flex flex-row items-center justify-between space-y-0 pb-2">
        <CardTitle class="text-sm font-medium">
          {{ $t('energy') }}
        </CardTitle>
        <CloudLightning class="h-4 w-4 text-muted-foreground" />
      </CardHeader>
      <CardContent>
        <div v-if="!power.isLoading" class="text-2xl font-bold">
          {{ currentCapacity }}
        </div>
        <Skeleton v-else class="w-12 h-8" />
        <p class="flex gap-2 text-xs text-muted-foreground">
          {{ $t('max_capacity') }}: <span v-if="!power.isLoading">{{
            hasMaxCapacity ? `${power.maxCapacity}mAh` : '—'
          }}</span>
          <Skeleton v-else class="w-12 h-4" />
        </p>
      </CardContent>
    </Card>
  </div>
</template>
