package com.tinyandr.smsbridge.client.ui

import org.junit.Assert.assertEquals
import org.junit.Test

/** Address / SIM formatting mirrored from the Windows renderer. */
class PhoneFmtTest {

    @Test
    fun `initials take the last two digits of a mobile number`() {
        assertEquals("78", PhoneFmt.initials("+8613912345678"))
        assertEquals("78", PhoneFmt.initials("13912345678"))
    }

    @Test
    fun `initials fall back for short codes and text senders`() {
        assertEquals("86", PhoneFmt.initials("10086"))
        assertEquals("AL", PhoneFmt.initials("alice"))
        assertEquals("?", PhoneFmt.initials(""))
        assertEquals("?", PhoneFmt.initials(null))
    }

    @Test
    fun `short address drops the country code`() {
        assertEquals("13912345678", PhoneFmt.shortAddress("+8613912345678"))
        assertEquals("13912345678", PhoneFmt.shortAddress("8613912345678"))
        assertEquals("10086", PhoneFmt.shortAddress("10086"))
        assertEquals("CMB", PhoneFmt.shortAddress("CMB"))
        assertEquals("", PhoneFmt.shortAddress(null))
    }

    @Test
    fun `phone is grouped 3 4 4`() {
        assertEquals("139 1234 5678", PhoneFmt.fmtPhone("+8613912345678"))
        assertEquals("10086", PhoneFmt.fmtPhone("10086"))
        assertEquals("", PhoneFmt.fmtPhone(null))
    }

    @Test
    fun `sim tail ignores the country code`() {
        assertEquals("2132", PhoneFmt.simTail("+8619973712132"))
        assertEquals("2132", PhoneFmt.simTail("19973712132"))
        assertEquals("", PhoneFmt.simTail(null))
    }

    @Test
    fun `mainland mobile detection`() {
        assertEquals(true, PhoneFmt.isMainlandMobile("+8613912345678"))
        assertEquals(false, PhoneFmt.isMainlandMobile("10086"))
    }
}
