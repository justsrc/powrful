import { buildPowerBarLayout } from '@/lib/powerBar'

import { describe, expect, it } from 'vitest'

describe('buildPowerBarLayout', () => {
  it('omits batteryIn during idle AC even when systemIn exceeds systemLoad', () => {
    const layout = buildPowerBarLayout({
      systemLoad: 18,
      systemIn: 22,
      efficiencyLoss: 0.5,
      brightnessPower: 3,
      heatpipePower: 5,
      isCharging: false,
      isExternalPower: true,
      isRemote: false,
    })

    expect(layout.parts).toEqual({
      powerLoss: 0.5,
      screen: 3,
      heatpipe: 5,
      systemOther: 10,
    })
    expect(layout.parts.batteryIn).toBeUndefined()
    expect(layout.sum).toBe(18.5)
  })

  it('includes batteryIn and efficiency loss when actively charging', () => {
    const layout = buildPowerBarLayout({
      systemLoad: 20,
      systemIn: 45,
      efficiencyLoss: 0.5,
      brightnessPower: 4,
      heatpipePower: 8,
      isCharging: true,
      isExternalPower: true,
      isRemote: false,
    })

    expect(layout.parts).toEqual({
      batteryIn: 25,
      powerLoss: 0.5,
      screen: 4,
      heatpipe: 8,
      systemOther: 8,
    })
    expect(layout.sum).toBe(45.5)
  })

  it('keeps total bar bounded on battery and clamps zero or non-finite inputs', () => {
    const overdrawn = buildPowerBarLayout({
      systemLoad: 10,
      systemIn: 0,
      efficiencyLoss: -0.2,
      brightnessPower: 6,
      heatpipePower: 5,
      isCharging: false,
      isExternalPower: false,
      isRemote: false,
    })
    expect(overdrawn.parts).toEqual({
      screen: 6,
      heatpipe: 5,
      systemOther: 0,
    })
    expect(overdrawn.sum).toBe(11)

    const empty = buildPowerBarLayout({
      systemLoad: Number.NaN,
      systemIn: -5,
      efficiencyLoss: Number.POSITIVE_INFINITY,
      brightnessPower: 0,
      heatpipePower: 0,
      isCharging: false,
      isExternalPower: false,
      isRemote: true,
    })
    expect(empty.parts).toEqual({ systemTotal: 0 })
    expect(empty.sum).toBe(1)
  })
})
