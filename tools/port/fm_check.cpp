// Runs the script of `same_output_as_ymfm` (crates/neogeo-hw/src/audio/fm.rs)
// with the original ymfm and prints the checksum of its output for each seed.

#include <cinttypes>
#include <cstdio>

// The FM templates are only instantiated in there.
#include "ymfm_opn.cpp"

// Channels of the YM2610 that exist.
static constexpr uint32_t CHANNELS = 0x36;

struct Script
{
	uint32_t v;
	uint32_t next()
	{
		v ^= v << 13;
		v ^= v >> 17;
		v ^= v << 5;
		return v;
	}
};

static uint64_t run(uint32_t seed, uint32_t samples)
{
	Script rnd{seed};
	ymfm::ymfm_interface host;
	ymfm::fm_engine_base<ymfm::opna_registers> fm(host);
	fm.reset();
	uint64_t sum = 0xCBF29CE484222325;
	for (uint32_t i = 0; i < samples; i++)
	{
		if (rnd.next() % 64 == 0)
		{
			for (uint32_t n = rnd.next() % 24; n != 0; n--)
			{
				uint32_t r = rnd.next();
				uint8_t v = rnd.next();
				switch (r % 16)
				{
					case 0:
					case 1: fm.write(0x28, v | ((r & 0x100) ? 0xF0 : 0)); break;
					case 2: fm.write(0x22, v & 0xF); break;
					case 3: fm.write(0x27, v & 0xC0); break;
					case 4: fm.engine_timer_expired(0); break;
					default: fm.write(0x30 + (r >> 8) % 0xD0 + (r >> 20 & 1) * 0x100, v); break;
				}
			}
		}
		fm.clock(CHANNELS);
		ymfm::ymfm_output<2> out;
		fm.output(out.clear(), 1, 32767, CHANNELS);
		for (int32_t v : out.data)
			sum = (sum ^ uint32_t(v)) * 0x100000001B3;
	}
	return sum;
}

int main()
{
	for (uint32_t seed = 1; seed <= 4; seed++)
		printf("(%u, 0x%016" PRIX64 ")\n", seed, run(seed, 200000));
}
