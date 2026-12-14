// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import HomePage from '../HomePage.vue'

describe('HomePage', () => {
  it('lists Media Cutter linking to ./media/', () => {
    const w = mount(HomePage)
    const link = w.findAll('a').find((a) => a.text().includes('Media Cutter'))
    expect(link).toBeDefined()
    expect(link!.attributes('href')).toBe('./media/')
  })
})
