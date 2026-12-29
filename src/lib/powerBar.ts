export interface PowerBarInput {
  systemLoad: number
  systemIn: number
  efficiencyLoss: number
  brightnessPower: number
  heatpipePower: number
  isCharging: boolean
  isExternalPower: boolean
  isRemote: boolean
}

export interface PowerBarLayout {
  parts: Record<string, number>
  offsets: Record<string, { left: number, rank: number }>
  sum: number
}

function nonNegative(value: number): number {
  return Number.isFinite(value) && value > 0
    ? value
    : 0
}

/**
 * Compute stacked bar segments and normalized offsets for local and remote power snapshots.
 */
export function buildPowerBarLayout(input: PowerBarInput): PowerBarLayout {
  const systemLoad = nonNegative(input.systemLoad)
  const systemIn = nonNegative(input.systemIn)
  const efficiencyLoss = nonNegative(input.efficiencyLoss)
  const onExternalPower = input.isCharging || input.isExternalPower

  const parts: Record<string, number> = {
    systemTotal: systemLoad,
  }

  if (onExternalPower) {
    // Only attribute surplus adapter delivery to battery charging when charging is active;
    // otherwise 1s lag on SMC PSTR vs PDTR creates transient Battery In segments on idle AC.
    const batteryIn = input.isCharging
      ? Math.max(systemIn - systemLoad, 0)
      : 0
    if (batteryIn > 0)
      parts.batteryIn = batteryIn
    if (efficiencyLoss > 0)
      parts.powerLoss = efficiencyLoss
  }

  if (!input.isRemote) {
    const screen = nonNegative(input.brightnessPower)
    const heatpipe = nonNegative(input.heatpipePower)
    parts.screen = screen
    parts.heatpipe = heatpipe
    parts.systemOther = Math.max(systemLoad - screen - heatpipe, 0)
    delete parts.systemTotal
  }

  let current = 0
  const offsets: Record<string, { left: number, rank: number }> = {}
  Object.entries(parts)
    .sort((a, b) => b[1] - a[1])
    .forEach(([key, value], rank) => {
      offsets[key] = { left: current, rank }
      current += value
    })

  const sum = input.isCharging
    ? Math.max(systemIn + efficiencyLoss, current)
    : Math.max(systemLoad, current)

  return {
    parts,
    offsets,
    sum: sum > 0
      ? sum
      : 1,
  }
}
