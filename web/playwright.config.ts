import { resolve } from 'node:path'
import { defineConfig, devices } from '@playwright/test'

// Several copies of the tests can run at once, each with a port range of its own.
const port = Number(process.env.OTM_TEST_PORT ?? 8190)
const media = Number(process.env.OTM_TEST_MEDIA_PORT ?? port + 1000)
const binary = resolve(process.env.OTM_BIN ?? '../target/debug/otm')

export default defineConfig({
  testDir: 'tests',
  outputDir: 'test-results',
  timeout: 60_000,
  expect: { timeout: 15_000 },
  fullyParallel: true,
  workers: 2,
  forbidOnly: !!process.env.CI,
  use: {
    baseURL: `http://localhost:${port}`,
    locale: 'en-US',
    // Without pictures: taking them holds up the page for seconds, and with it every video.
    trace: { mode: 'retain-on-failure', screenshots: false },
  },
  projects: [
    {
      name: 'chromium',
      use: {
        ...devices['Desktop Chrome'],
        // Use the installed Chrome with PLAYWRIGHT_CHANNEL=chrome.
        ...(process.env.PLAYWRIGHT_CHANNEL && { channel: process.env.PLAYWRIGHT_CHANNEL }),
        permissions: ['camera', 'microphone', 'clipboard-read', 'clipboard-write'],
        launchOptions: {
          args: [
            '--mute-audio',
            '--use-fake-device-for-media-stream',
            // On busy Windows computers the process for cameras dies now and then, and the camera with it.
            '--enable-features=RunVideoCaptureServiceInBrowserProcess',
            '--use-fake-ui-for-media-stream',
            '--auto-select-desktop-capture-source=Entire screen',
            // Backgrounds need WebGL, also on a computer without a graphics card like the CI.
            '--enable-unsafe-swiftshader',
          ],
        },
      },
    },
    {
      name: 'firefox',
      use: {
        ...devices['Desktop Firefox'],
        launchOptions: {
          firefoxUserPrefs: {
            'media.navigator.streams.fake': true,
            'media.navigator.permission.disabled': true,
            // Its pretended microphone beeps, and nobody wants to hear that from the speakers.
            'media.volume_scale': '0.0',
            // Backgrounds need WebGL, also on a computer without a graphics card like the CI.
            'webgl.force-enabled': true,
          },
        },
      },
    },
  ],
  webServer: [
    { command: `node tests/provider.mjs ${port + 1}`, url: `http://127.0.0.1:${port + 2}` },
    // Without --public-ip 127.0.0.1, since Firefox makes no media connection to that address.
    {
      command: `"${binary}" --listen 127.0.0.1:${port} --media-port ${media} --data-dir test-results/data`,
      env: {
        OTM_CONFIG: 'none.env',
        OTM_EMBED_ORIGINS: `http://localhost:${port + 3}`,
        // Lets tests come from different addresses, since one address may only start 30 meetings.
        OTM_TRUST_PROXY: 'true',
        OTM_SPEECH: 'bridge',
        OTM_SPEECH_URL: `ws://127.0.0.1:${port + 1}`,
        OTM_TEXT_URL: `http://127.0.0.1:${port + 2}`,
        OTM_SMTP_URL: `smtp://127.0.0.1:${port + 4}`,
        OTM_MAIL_FROM: 'meet@example.com',
      },
      url: `http://localhost:${port}/health`,
      reuseExistingServer: false,
    },
  ],
})
