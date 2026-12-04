use canopus_abi::{CanopusContext, ContextV1, ServicesV1Head, SVC_LAUNCHER};
use core::mem::offset_of;

const REQUIRED_CONTEXT_SIZE: usize = offset_of!(CanopusContext, quickapp);

pub(crate) unsafe fn services_has(ctx: *const ContextV1, group: u32, min_version: u8) -> bool {
    let context = ctx.cast::<CanopusContext>();
    if context.is_null()
        || group > SVC_LAUNCHER
        || unsafe { (*context).struct_size } < REQUIRED_CONTEXT_SIZE as u32
    {
        return false;
    }
    let services = unsafe { (*context).services }.cast::<ServicesV1Head>();
    let version_offset = offset_of!(ServicesV1Head, group_version) + group as usize;
    if services.is_null() || unsafe { (*services).struct_size } <= version_offset as u32 {
        return false;
    }
    let version = unsafe { services.cast::<u8>().add(version_offset).read() };
    version != 0 && version >= min_version
}

#[cfg(test)]
mod tests {
    use super::*;
    use canopus_abi::{SVC_CONNECT, SVC_FS, SVC_GROUP_COUNT, SVC_QUICKAPP, SVC_TIME};
    use core::mem::size_of;

    #[test]
    fn probes_services_without_requiring_the_quickapp_tail() {
        let mut services = ServicesV1Head {
            struct_size: size_of::<ServicesV1Head>() as u32,
            group_version: [0; SVC_GROUP_COUNT as usize],
        };
        services.group_version[SVC_TIME as usize] = 2;
        services.group_version[SVC_FS as usize] = 1;
        services.group_version[SVC_LAUNCHER as usize] = 1;
        services.group_version[SVC_QUICKAPP as usize] = 1;
        let mut context: CanopusContext = unsafe { core::mem::zeroed() };
        context.services = (&services as *const ServicesV1Head).cast();

        for context_size in [REQUIRED_CONTEXT_SIZE, size_of::<CanopusContext>()] {
            context.struct_size = context_size as u32;
            let ctx = (&context as *const CanopusContext).cast();
            assert!(unsafe { services_has(ctx, SVC_TIME, 2) });
            assert!(unsafe { services_has(ctx, SVC_FS, 1) });
            assert!(unsafe { services_has(ctx, SVC_LAUNCHER, 1) });
            assert!(!unsafe { services_has(ctx, SVC_CONNECT, 1) });
            assert!(!unsafe { services_has(ctx, SVC_FS, 2) });
            assert!(!unsafe { services_has(ctx, SVC_QUICKAPP, 1) });
        }

        context.struct_size = REQUIRED_CONTEXT_SIZE as u32 - 1;
        assert!(!unsafe { services_has((&context as *const CanopusContext).cast(), SVC_TIME, 1) });
    }
}
